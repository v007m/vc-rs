//! The config's `http.tls` and an auth's `clientCert` (D350), as written: the engine
//! renders and reads them when the run starts.

use indexmap::IndexMap;
use vc_model::{
    ClientCert, ClientMaterial, Config, FILE_KEY, Part, ProfileId, Template, TemplateValue, TlsClient, TlsClientId,
    TlsConfig,
};
use vc_parser::Node;

use super::{Build, Built, read};
use crate::link::project::Source;
use crate::link::{assets, project};
use crate::parts::Piece;

/// The `clientCert` that sends no certificate.
pub const NO_CLIENT_CERT: &str = "none";

impl<'a> Build<'_, 'a> {
    /// `config` with `http.tls`.
    pub fn tls(&mut self, source: &Source<'a>, config: Config) -> Built<Config> {
        let Some(tls) = project::tls(source.root) else { return Ok(config) };
        let mut clients = IndexMap::new();
        for node in project::tls_clients(source.root) {
            let Some(client) = self.tls_client(source, node)? else { continue };
            clients.entry(client.id).or_insert(client);
        }
        Ok(Config { http_tls: TlsConfig { ca: ca(source, tls), clients }, ..config })
    }

    /// An auth's `clientCert`.
    pub fn client_cert(&mut self, node: &Node) -> Built<Option<ClientCert>> {
        match project::text(node, "clientCert") {
            None => Ok(None),
            Some(NO_CLIENT_CERT) => Ok(Some(ClientCert::Off)),
            Some(id) => Ok(Some(ClientCert::Named(TlsClientId::new(self.sym(id)?)))),
        }
    }

    fn tls_client(&mut self, source: &Source<'a>, node: &Node) -> Built<Option<TlsClient>> {
        let (Some(id), Some(material)) = (project::text(node, "id"), material(source, node)) else {
            return Ok(None);
        };
        let mut profiles = Vec::new();
        for profile in read::texts(node, "profiles") {
            profiles.push(ProfileId::new(self.sym(&profile)?));
        }
        Ok(Some(TlsClient {
            id: TlsClientId::new(self.sym(id)?),
            name: read::owned(node, "name"),
            hosts: read::texts(node, "hosts"),
            profiles,
            material,
        }))
    }
}

/// `ca`: one PEM text or `{$file}`, or a list of them.
fn ca(source: &Source<'_>, tls: &Node) -> Vec<Template> {
    let Some(ca) = tls.get("ca") else { return Vec::new() };
    if !matches!(ca.value, vc_parser::Value::Seq(_)) {
        return pem(source, ca).into_iter().collect();
    }
    let lowered = match source.piece(ca) {
        Some(Piece::Value(TemplateValue::List(items))) => items.as_slice(),
        _ => &[],
    };
    ca.items()
        .iter()
        .enumerate()
        .filter_map(|(at, item)| file_ref(source, item).or_else(|| text(lowered.get(at)?)))
        .collect()
}

/// The template a lowered `ca` item is, when it is text.
fn text(value: &TemplateValue) -> Option<Template> {
    match value {
        TemplateValue::String(template) => Some(template.clone()),
        _ => None,
    }
}

/// PEM text as a template, or the project path of a `{$file: path}` as a literal one: the run
/// reads a value that is not PEM as that path (D875).
fn pem(source: &Source<'_>, node: &Node) -> Option<Template> {
    if let Some(file) = file_ref(source, node) {
        return Some(file);
    }
    match source.piece(node)? {
        Piece::Template(template) | Piece::Value(TemplateValue::String(template)) => Some(template.clone()),
        _ => None,
    }
}

/// The literal template of the project path a `{$file: path}` at `node` names.
fn file_ref(source: &Source<'_>, node: &Node) -> Option<Template> {
    let [only] = node.entries() else { return None };
    let path = assets::resolve(&assets::folder(source.path), only.value.as_str().filter(|_| only.key == FILE_KEY)?)?;
    Some(Template { parts: vec![Part::Literal(path)] })
}

/// `pkcs12` with its `passphrase`, or `cert` and `key`; `None` when neither is whole.
fn material(source: &Source<'_>, node: &Node) -> Option<ClientMaterial> {
    let template = |key: &str| node.get(key).and_then(|value| read::template(source, value));
    if let Some(file) = template("pkcs12") {
        return Some(ClientMaterial::Pkcs12 { file, passphrase: template("passphrase") });
    }
    let pem = |key: &str| node.get(key).and_then(|value| pem(source, value));
    Some(ClientMaterial::Pem { cert: pem("cert")?, key: pem("key")? })
}
