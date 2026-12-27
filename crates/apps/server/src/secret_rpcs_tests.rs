use vc_contracts::engine::v1 as wire;

use super::{list_secrets, remove_secrets, set_secret};
use crate::Code;
use crate::engine_fixture::project;

#[tokio::test]
async fn a_project_keeps_no_secret_in_the_keychain_and_a_value_is_never_echoed() {
    let (_dir, api) = project();
    let value = "v-never-echoed-7731";
    let set = wire::SetSecretRequest { name: "TOKEN".into(), value: value.into() };
    let refused = set_secret(api.clone(), set).await.unwrap_err();
    assert_eq!(refused.code, Code::InvalidArgument);
    assert!(
        refused.message.contains("only the Scratch Pad") && !refused.message.contains(value),
        "{}",
        refused.message
    );
    let listed = list_secrets(api.clone(), wire::ListScratchpadSecretsRequest {}).await.unwrap_err();
    assert_eq!(listed.code, Code::InvalidArgument);
    let all = wire::RemoveSecretsRequest { all: true, ..wire::RemoveSecretsRequest::default() };
    assert_eq!(remove_secrets(api, all).await.unwrap_err().code, Code::InvalidArgument);
}
