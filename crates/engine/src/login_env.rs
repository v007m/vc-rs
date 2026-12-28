//! The login shell's environment (D1605). An app started from the Dock or a file manager gets
//! the system's bare `PATH` and none of the variables the user's shell exports, so `${env.X}`
//! and the `env` secrets provider would read nothing and `node` or `varlock` would not be
//! found. The desktop reads the login shell's variables once and hands them to
//! [`crate::EngineBuilder::login_environment`]; they are laid over the process environment the
//! engine reads, and given to every program the engine starts under the spec's own variables.

use std::sync::Arc;

use async_trait::async_trait;
use vc_adapter_system::SystemEnvironment;
use vc_interfaces::{CommandError, CommandOutput, CommandRunner, CommandSpec, Environment, RunningProcess};

/// The login shell's variables, by name.
pub type LoginVars = Vec<(String, String)>;

/// The environment and command runner the engine uses.
pub type LoginPorts = (Option<Arc<dyn Environment>>, Arc<dyn CommandRunner>);

/// `environment` (the process's when `None`) with the login shell's `vars` over it, and
/// `commands` starting every program with them; both as given when there are none.
pub fn applied(vars: Option<LoginVars>, (environment, commands): LoginPorts) -> LoginPorts {
    let Some(vars) = vars else { return (environment, commands) };
    let under =
        environment.map_or_else(SystemEnvironment::capture, |given| SystemEnvironment::snapshot(given.as_ref()));
    let vars: Arc<[(String, String)]> = vars.into();
    let environment = under.with_overrides(vars.iter().cloned());
    (Some(Arc::new(environment)), Arc::new(LoginCommands { inner: commands, vars }))
}

/// A [`CommandRunner`] that starts each program with the login shell's variables, then the
/// spec's own, which win (a decorator over the runner it was given).
struct LoginCommands {
    inner: Arc<dyn CommandRunner>,
    vars: Arc<[(String, String)]>,
}

impl LoginCommands {
    /// `spec` with the login variables ahead of its own.
    fn with_login(&self, spec: &CommandSpec) -> CommandSpec {
        let mut spec = spec.clone();
        spec.env = self.vars.iter().cloned().chain(spec.env).collect();
        spec
    }
}

#[async_trait]
impl CommandRunner for LoginCommands {
    async fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, CommandError> {
        self.inner.run(&self.with_login(spec)).await
    }

    async fn spawn(&self, spec: &CommandSpec) -> Result<Arc<dyn RunningProcess>, CommandError> {
        self.inner.spawn(&self.with_login(spec)).await
    }
}

#[cfg(test)]
#[path = "login_env_tests.rs"]
mod tests;
