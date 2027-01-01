package main

import (
	"errors"
	"fmt"
	"path/filepath"

	"github.com/sigstore/sigstore-go/pkg/bundle"
	"github.com/sigstore/sigstore-go/pkg/fulcio/certificate"
	"github.com/sigstore/sigstore-go/pkg/root"
	"github.com/sigstore/sigstore-go/pkg/tuf"
	"github.com/sigstore/sigstore-go/pkg/verify"
)

// The signer a release archive's attestation must name (D1910): GitHub Actions' OIDC issuer,
// this repository, and its release workflow run for the installer's own version tag.
const (
	issuer     = "https://token.actions.githubusercontent.com"
	repository = "https://github.com/v007m/vc-rs"
	workflow   = repository + "/.github/workflows/release.yml"
	provenance = "https://slsa.dev/provenance/v1"
)

// signer is the certificate identity of the release workflow run for the tag version.
func signer(version string) (verify.CertificateIdentity, error) {
	ref := "refs/tags/" + version
	san, err := verify.NewSANMatcher(workflow+"@"+ref, "")
	if err != nil {
		return verify.CertificateIdentity{}, err
	}
	iss, err := verify.NewIssuerMatcher(issuer, "")
	if err != nil {
		return verify.CertificateIdentity{}, err
	}
	return verify.NewCertificateIdentity(san, iss, certificate.Extensions{
		SourceRepositoryURI: repository,
		SourceRepositoryRef: ref,
		BuildConfigURI:      workflow + "@" + ref,
		RunnerEnvironment:   "github-hosted",
	})
}

// sigstoreCheck verifies bundles against Sigstore's public-good trust root, which TUF fetches
// and keeps in the cache folder.
func sigstoreCheck(cacheDir string) func([][]byte, []byte, string) error {
	return func(bundles [][]byte, digest []byte, version string) error {
		opts := tuf.DefaultOptions().WithCachePath(filepath.Join(cacheDir, "vibranium", "sigstore-tuf"))
		trusted, err := root.FetchTrustedRootWithOptions(opts)
		if err != nil {
			return fmt.Errorf("cannot fetch Sigstore's trust root: %w", err)
		}
		return verifyBundles(trusted, bundles, digest, version)
	}
}

// verifyBundles passes when one bundle is a SLSA provenance attestation of digest, logged in
// Rekor with a signed timestamp, and signed by the release workflow for version.
func verifyBundles(trusted root.TrustedMaterial, bundles [][]byte, digest []byte, version string) error {
	verifier, err := verify.NewVerifier(trusted, verify.WithSignedCertificateTimestamps(1),
		verify.WithTransparencyLog(1), verify.WithObserverTimestamps(1))
	if err != nil {
		return err
	}
	identity, err := signer(version)
	if err != nil {
		return err
	}
	policy := verify.NewPolicy(verify.WithArtifactDigest("sha256", digest), verify.WithCertificateIdentity(identity))
	errs := []error{errors.New("no attestation")}
	for _, raw := range bundles {
		var b bundle.Bundle
		if err = b.UnmarshalJSON(raw); err != nil {
			errs = append(errs, err)
			continue
		}
		result, verr := verifier.Verify(&b, policy)
		switch {
		case verr != nil:
			errs = append(errs, verr)
		case result.Statement == nil || result.Statement.GetPredicateType() != provenance:
			errs = append(errs, errors.New("an attestation is not SLSA build provenance"))
		default:
			return nil
		}
	}
	return fmt.Errorf("its build attestation does not verify as made by %s for %s: %w", workflow, version,
		errors.Join(errs[min(1, len(errs)-1):]...))
}
