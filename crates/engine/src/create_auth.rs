//! `vc new auth`: an auth definition appended to the config's `auth` list. A credential is
//! written only as a template (`${secret.PARTNER_TOKEN}`), never as itself; one the type needs
//! and the author left out is a `${secret.…}` placeholder, declared in `.env.schema`, with a
//! note that it needs a value before a run. Any other key the type needs and the author left
//! out is theirs to add (D961): the guard lets its V1005 pass, [`Added::missing`] and a note list it,
//! `--field key=value` gives it (a dotted key, `claims.iss`, writes a nested map), and `vc check`
//! reports it until it is set. A given value that names a var or cert the project lacks is
//! written too, and a note lists what `vc check` then reports (D980).

use std::ops::Range;

use vc_compiler::{camel_id, is_camel_id};
use vc_diagnostics::{Code, Diagnostic};
use vc_model::{AUTH_NEEDS, DEFAULT_SECRETS_SCHEMA, FileKind, auth_needs, auth_own_needs, secret_name};
use vc_parser::write_text;

use crate::authoring::{Authoring, item, refused};
use crate::create::{DOCS, ListItem, commented_item};
use crate::edit::{Changes, declaring, internal};
use crate::{Added, Engine, EngineError};

/// The keys worth asking for that a type does not need, by type.
const OPTIONAL: [(&str, &[&str]); 6] = [
    ("apiKey", &["in"]),
    ("oauth2ClientCredentials", &["clientSecret", "audience"]),
    ("awsSigV4", &["sessionToken", "payloadSigning"]),
    ("digest", &["algorithm", "qop"]),
    ("oauth2DeviceCode", &["clientSecret", "refreshToken"]),
    ("oauth2TokenExchange", &["subjectAuth", "clientId", "clientSecret", "audience"]),
];

/// The key no prompt asks for: a flow's `requests` are a list.
const UNASKED: &str = "requests";

/// The nested keys a type needs that no table lists as a setting, by type.
const NESTED: [(&str, &[&str]); 1] = [("oauth2JwtBearer", &["claims.iss"])];

/// The fields that hold a credential, so are written only as templates. An AWS access key ID is
/// one, as the other half of its secret key (D444); so is a JWT's signing `key`.
const SECRET: [&str; 11] = [
    "password",
    "token",
    "value",
    "clientSecret",
    "refreshToken",
    "accessKeyId",
    "secretAccessKey",
    "sessionToken",
    "key",
    "subjectToken",
    "actorToken",
];

/// What `vc new auth` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct NewAuth {
    /// The auth's ID: `partnerToken`.
    pub id: String,
    /// Its type: `bearer`.
    pub auth_type: String,
    /// The fields given, each `(name, value)`; one left out is not written.
    pub fields: Vec<(String, String)>,
}

/// The fields `vc new auth` asks for, for `auth_type`, in order; none for an unknown type.
///
/// They are every key the type needs ([`vc_model::AUTH_NEEDS`] and [`vc_model::AUTH_OWN_NEEDS`],
/// such as an `mtls` auth's `clientCert`) but a flow's `requests`, then the optional ones worth
/// asking for.
#[must_use]
pub fn auth_fields(auth_type: &str) -> Vec<&'static str> {
    let needs = auth_needs(auth_type).unwrap_or_default().iter().chain(auth_own_needs(auth_type));
    let needs = needs.filter(|key| **key != UNASKED);
    let nested = NESTED.iter().filter(|(name, _)| *name == auth_type).flat_map(|(_, keys)| keys.iter());
    let needs = needs.chain(nested);
    let optional = OPTIONAL.iter().filter(|(name, _)| *name == auth_type).flat_map(|(_, keys)| keys.iter());
    needs.chain(optional).copied().collect()
}

/// Each credential an auth needs and was not given, with the secret written for it.
type Placeholders = Vec<(&'static str, String)>;

impl Engine {
    /// The change that appends an auth definition to the config.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] for an ID that breaks the convention (with the one it suggests),
    /// one the config already has, an unknown type, a field the type does not take, a
    /// credential that is not a template, or a change the guard refuses.
    pub fn new_auth(&self, request: &NewAuth) -> Result<Added, EngineError> {
        let id = request.id.as_str();
        if !is_camel_id(id) {
            let help = format!("did you mean `{}`? Auth IDs are camelCase nouns", camel_id(id));
            return Err(refused(format!("`{id}` breaks the ID convention"), &help));
        }
        let (yaml, placeholders) = auth_yaml(request)?;
        let missing = unset(request);
        let project = self.authoring()?;
        let config = project.entries().find(|(_, found)| found.kind() == Some(FileKind::Config));
        let opened = Authoring::open(config.ok_or_else(|| internal("a project without its config"))?)?;
        if item(opened.document.root(), "auth", id).is_some() {
            return Err(refused(format!("the config already has the auth `{id}`"), "pick another ID"));
        }
        let comment = format!("# {id} · {} · keys: {DOCS}config/auth/", request.auth_type);
        let (change, line) = commented_item(&opened, &ListItem { list: "auth", yaml: &yaml, comment: &comment })?;
        let path = change.path.clone();
        let mut changes = Changes { files: vec![change], titles: vec![format!("Add auth {id}")] };
        self.declare_placeholders(&placeholders, &mut changes)?;
        changes.titles.extend(missing.iter().map(|key| not_set(key)));
        let entry = Entry { path: &path, lines: line..line + yaml.lines().count() };
        let mut changes =
            self.guarded_expecting(&project, (changes, &|new: &Diagnostic, at: &str| entry.leaves(new, at)))?;
        changes.titles.extend(self.lacks(&entry, &changes)?);
        Ok(Added { changes, id: id.to_owned(), path, line, missing })
    }

    /// Declares in `.env.schema` each of the `missing` placeholder secrets, or says where to when
    /// the project has no schema; and notes that each needs a value before a run can use it.
    fn declare_placeholders(&self, missing: &Placeholders, changes: &mut Changes) -> Result<(), EngineError> {
        if missing.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = missing.iter().map(|(_, name)| name.as_str()).collect();
        match self.secrets_schema()? {
            Some(schema) => {
                if let Some((change, added)) = declaring(&schema, &names) {
                    changes.titles.push(format!("Declare {} in {DEFAULT_SECRETS_SCHEMA}", added.join(", ")));
                    changes.files.push(change);
                }
            }
            None => changes.titles.push(format!("add {} to {DEFAULT_SECRETS_SCHEMA}", names.join("=, ") + "=")),
        }
        let needs_value = |name: &&str| {
            format!("set `{name}` in `.env` or the environment; runs stop with V5114 until it has a value")
        };
        changes.titles.extend(names.iter().map(needs_value));
        Ok(())
    }
}

/// The note for a key the author left out: `--field` gives it, or it is theirs to write.
fn not_set(key: &str) -> String {
    if key == UNASKED {
        format!("`{key}` is not set: add it by hand")
    } else {
        format!("`{key}` is not set: add it, or run again with `--field {key}=…`")
    }
}

/// Where the new auth entry is written: its file and lines.
struct Entry<'p> {
    path: &'p str,
    lines: Range<usize>,
}

impl Entry<'_> {
    /// Whether `new`, in the file at `at`, is one the entry may add: a key its type needs and
    /// the author left out (V1005), or a given value naming a var or cert the project lacks
    /// (V2101, V2002), which a note then lists.
    fn leaves(&self, new: &Diagnostic, at: &str) -> bool {
        let line = usize::try_from(new.primary.span.start.line).unwrap_or(usize::MAX);
        let ours = at == self.path && self.lines.contains(&line);
        ours && matches!(new.code, Code::V1005 | Code::V2101 | Code::V2002)
    }
}

impl Engine {
    /// A note for each V2101 or V2002 the written entry makes: what `vc check` will report.
    fn lacks(&self, entry: &Entry<'_>, changes: &Changes) -> Result<Vec<String>, EngineError> {
        let after = self.compiled_with(&changes.files)?;
        let path = |found: &Diagnostic| after.files.get(found.primary.span.file).map(|file| file.path.to_string());
        let lacking = after.diagnostics.iter().filter(|found| matches!(found.code, Code::V2101 | Code::V2002));
        let ours = lacking.filter(|found| path(found).is_some_and(|at| entry.leaves(found, &at)));
        let notes = ours.map(|found| format!("`vc check` will report {}: {}", found.code, found.message));
        Ok(notes.fold(Vec::new(), |mut all, note| {
            if !all.contains(&note) {
                all.push(note);
            }
            all
        }))
    }
}

/// The auth's YAML, the `id:` line first, after checking its type and fields; and the
/// placeholder secrets it writes.
fn auth_yaml(request: &NewAuth) -> Result<(String, Placeholders), EngineError> {
    let auth_type = request.auth_type.as_str();
    let Some(needs) = auth_needs(auth_type) else {
        let types: Vec<&str> = AUTH_NEEDS.iter().map(|(name, _)| *name).collect();
        return Err(refused(
            format!("there is no auth type `{auth_type}`"),
            &format!("use one of {}", types.join(", ")),
        ));
    };
    let takes = auth_fields(auth_type);
    let mut lines = vec![format!("id: {}", request.id), format!("type: {auth_type}")];
    for (field, value) in request.fields.iter().filter(|(_, value)| !value.trim().is_empty()) {
        if !takes.contains(&field.as_str()) {
            return Err(refused(
                format!("{} auth has no `{field}`", vc_compiler::article(&format!("`{auth_type}`"))),
                &format!("it takes {}", takes.join(", ")),
            ));
        }
        if SECRET.contains(&field.as_str()) && !value.contains("${") {
            let help =
                "write it as a template, such as `${secret.PARTNER_TOKEN}`, and declare the secret in `.env.schema`";
            return Err(refused(format!("`{field}` is a credential, so it is never written to YAML as itself"), help));
        }
        push_field(&mut lines, field, &write_text(value.trim(), false));
    }
    let missing = placeholders(request, needs);
    lines.extend(missing.iter().map(|(field, name)| format!("{field}: ${{secret.{name}}}")));
    Ok((lines.join("\n"), missing))
}

/// Adds `field: value` to `lines`; a dotted `claims.iss` is `iss` in the map `claims`, which joins
/// the others written for it.
fn push_field(lines: &mut Vec<String>, field: &str, value: &str) {
    let Some((head, tail)) = field.split_once('.') else { return lines.push(format!("{field}: {value}")) };
    let opened = format!("{head}:");
    let child = format!("  {tail}: {value}");
    let Some(at) = lines.iter().position(|line| *line == opened) else {
        return lines.extend([opened, child]);
    };
    let end = lines.iter().skip(at + 1).take_while(|line| line.starts_with("  ")).count();
    lines.insert(at + 1 + end, child);
}

/// The keys the type needs that were not given and are not credentials, so nothing is written for
/// them: `vc check` reports each as V1005.
fn unset(request: &NewAuth) -> Vec<String> {
    let kind = request.auth_type.as_str();
    let nested = NESTED.iter().filter(|(name, _)| *name == kind).flat_map(|(_, keys)| keys.iter());
    let needs = auth_needs(kind).unwrap_or_default().iter().chain(auth_own_needs(kind)).chain(nested);
    let given = |field: &str| request.fields.iter().any(|(name, value)| name == field && !value.trim().is_empty());
    needs.filter(|field| !SECRET.contains(field) && !given(field)).map(|field| (*field).to_owned()).collect()
}

/// Each credential the type needs that was not given, with the secret written for it, named
/// after the auth and the field (`partnerToken`'s `token` is `PARTNER_TOKEN_TOKEN`).
fn placeholders(request: &NewAuth, needs: &[&'static str]) -> Placeholders {
    let given = |field: &str| request.fields.iter().any(|(name, value)| name == field && !value.trim().is_empty());
    let missing = needs.iter().filter(|field| SECRET.contains(field) && !given(field));
    missing.map(|field| (*field, secret_name(&format!("{} {field}", request.id)))).collect()
}

#[cfg(test)]
mod tests {
    use super::{NewAuth, auth_fields, auth_yaml, unset};

    fn request(auth_type: &str, fields: &[(&str, &str)]) -> NewAuth {
        let fields = fields.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        NewAuth { id: "partnerToken".to_owned(), auth_type: auth_type.to_owned(), fields }
    }

    /// `vc new auth` writes no old spelling, for any type and any field it asks for (D844).
    #[test]
    fn a_written_auth_has_no_old_spelling_for_any_type() {
        use vc_diagnostics::Code;
        use vc_model::{ContentHash, SourceFile, SourcePath};
        for (name, _) in vc_model::AUTH_NEEDS {
            let given: Vec<(&str, &str)> = auth_fields(name).into_iter().map(|field| (field, "${var.x}")).collect();
            let (yaml, _) = auth_yaml(&request(name, &given)).unwrap();
            let indented = yaml.lines().enumerate().fold(String::new(), |mut text, (n, line)| {
                text.push_str(if n == 0 { "  - " } else { "    " });
                text.push_str(line);
                text.push('\n');
                text
            });
            let config = format!(
                "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{x: y}}\nauth:\n{indented}"
            );
            let file = SourceFile {
                path: SourcePath::new("vibranium.config.yaml").unwrap(),
                text: config,
                hash: ContentHash::new([0; 32]),
            };
            let compiled = vc_compiler::compile(vc_compiler::CompileInput { files: vec![file], ..Default::default() });
            let old: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V1019).collect();
            assert!(old.is_empty(), "{name}: {old:?}");
        }
    }

    #[test]
    fn a_basic_auth_without_username_lists_it_as_missing() {
        let basic = NewAuth { id: "myBasic".to_owned(), auth_type: "basic".to_owned(), fields: Vec::new() };
        assert_eq!(unset(&basic), ["username"]);
    }

    #[test]
    fn a_field_given_is_written_and_not_missing() {
        let given = request("basic", &[("username", "${var.user}")]);
        assert!(unset(&given).is_empty(), "{:?}", unset(&given));
        let (yaml, _) = auth_yaml(&given).unwrap();
        assert!(yaml.contains("username: ${var.user}"), "{yaml}");
        let blank = request("oauth2ClientCredentials", &[("clientId", " ")]);
        assert_eq!(unset(&blank), ["tokenUrl", "clientId"], "a blank answer is not given");
        assert_eq!(unset(&request("flow", &[])), ["requests"]);
        assert!(unset(&request("bearer", &[])).is_empty(), "a credential gets a placeholder, not a miss");
    }

    #[test]
    fn a_dotted_key_is_a_nested_map_and_a_jwt_bearer_needs_claims_iss() {
        let given = request("oauth2JwtBearer", &[("claims.iss", "me"), ("alg", "RS256")]);
        let (yaml, _) = auth_yaml(&given).unwrap();
        assert!(yaml.contains("claims:\n  iss: me\nalg: RS256"), "{yaml}");
        assert_eq!(unset(&request("oauth2JwtBearer", &[])), ["tokenUrl", "alg", "claims.iss"]);
        assert!(!unset(&given).contains(&"claims.iss".to_owned()));
        let refused = auth_yaml(&request("oauth2JwtBearer", &[("nope", "x")])).unwrap_err().to_string();
        assert!(refused.starts_with("an `oauth2JwtBearer` auth has no `nope`"), "{refused}");
    }

    #[test]
    fn each_type_asks_for_its_own_fields() {
        assert_eq!(auth_fields("bearer"), ["token"]);
        assert_eq!(auth_fields("basic"), ["username", "password"]);
        assert_eq!(auth_fields("apiKey"), ["name", "value", "in"]);
        assert_eq!(auth_fields("oauth2ClientCredentials"), ["tokenUrl", "clientId", "clientSecret", "audience"]);
        assert_eq!(auth_fields("flow"), [""; 0]);
        assert_eq!(auth_fields("mtls"), ["clientCert"]);
        let sigv4 = ["region", "service", "accessKeyId", "secretAccessKey", "sessionToken", "payloadSigning"];
        assert_eq!(auth_fields("awsSigV4"), sigv4);
        assert_eq!(auth_fields("nope"), [""; 0]);
    }

    #[test]
    fn digest_device_code_and_token_exchange_ask_their_optional_keys_too() {
        assert_eq!(auth_fields("digest"), ["username", "password", "algorithm", "qop"]);
        let device = ["deviceAuthorizationUrl", "tokenUrl", "clientId", "clientSecret", "refreshToken"];
        assert_eq!(auth_fields("oauth2DeviceCode"), device);
        assert_eq!(
            auth_fields("oauth2TokenExchange"),
            ["tokenUrl", "subjectAuth", "clientId", "clientSecret", "audience"]
        );
    }

    #[test]
    fn an_auth_is_written_with_the_fields_given() {
        let yaml = |auth: &NewAuth| auth_yaml(auth).ok().map(|(yaml, missing)| (yaml, missing.len()));
        let given = yaml(&request("bearer", &[("token", "${secret.PARTNER_TOKEN}")]));
        assert_eq!(given, Some(("id: partnerToken\ntype: bearer\ntoken: ${secret.PARTNER_TOKEN}".into(), 0)));
        let blank = auth_yaml(&request("bearer", &[("token", " ")])).ok();
        let placeholder = vec![("token", "PARTNER_TOKEN_TOKEN".to_owned())];
        assert_eq!(
            blank,
            Some(("id: partnerToken\ntype: bearer\ntoken: ${secret.PARTNER_TOKEN_TOKEN}".into(), placeholder))
        );
        assert_eq!(
            yaml(&request("basic", &[("username", "${var.user}")])),
            Some((
                "id: partnerToken\ntype: basic\nusername: ${var.user}\npassword: ${secret.PARTNER_TOKEN_PASSWORD}"
                    .into(),
                1
            ))
        );
        assert_eq!(yaml(&request("oauth2ClientCredentials", &[])).map(|(_, missing)| missing), Some(0));
        let mtls = yaml(&request("mtls", &[("clientCert", "partnerCert")]));
        assert_eq!(mtls, Some(("id: partnerToken\ntype: mtls\nclientCert: partnerCert".into(), 0)));
        let sigv4 = auth_yaml(&request("awsSigV4", &[("region", "us-east-1"), ("payloadSigning", "unsigned")])).ok();
        let keys = "accessKeyId: ${secret.PARTNER_TOKEN_ACCESS_KEY_ID}\n\
                    secretAccessKey: ${secret.PARTNER_TOKEN_SECRET_ACCESS_KEY}";
        let written = format!("id: partnerToken\ntype: awsSigV4\nregion: us-east-1\npayloadSigning: unsigned\n{keys}");
        assert_eq!(sigv4.map(|(yaml, missing)| (yaml, missing.len())), Some((written, 2)), "`service` is the author's");
    }

    #[test]
    fn each_type_asks_for_every_key_it_needs_but_a_flow_s_requests() {
        for (name, needs) in vc_model::AUTH_NEEDS.into_iter().chain(vc_model::AUTH_OWN_NEEDS) {
            let asked = auth_fields(name);
            let left: Vec<&&str> = needs.iter().filter(|key| !asked.contains(key)).collect();
            assert_eq!(left, if name == "flow" { vec![&"requests"] } else { vec![] }, "{name}");
        }
    }

    #[test]
    fn refuses_a_credential_as_itself_a_foreign_field_and_an_unknown_type() {
        assert!(auth_yaml(&request("bearer", &[("token", "eyJhbGciOi")])).is_err());
        assert!(auth_yaml(&request("bearer", &[("username", "ann")])).is_err());
        assert!(auth_yaml(&request("bearr", &[])).is_err());
        for key in ["accessKeyId", "secretAccessKey", "sessionToken"] {
            assert!(auth_yaml(&request("awsSigV4", &[(key, "AKIAIOSFODNN7EXAMPLE")])).is_err(), "{key}");
        }
    }
}
