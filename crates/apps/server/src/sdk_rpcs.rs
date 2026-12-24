//! The RPCs only `vc sdk serve` serves (D334): `Compile` keeps the program its overlay compiles
//! to under a handle, `Run` runs and `Plan` plans a handle's program (or the files on disk
//! without one), its callbacks sent back to the SDK (D1072, D1076), `Export` gives a handle's
//! overlay files as YAML less what only the SDK's runner can run (D1075), and `Release` drops a
//! handle. The handles live in the session's [`Programs`].

use std::sync::Arc;

use tokio::runtime::Handle;
use vc_contracts::engine::v1 as wire;
use vc_engine::Callbacks;

use crate::engine_api::{EngineApi, Rpcs};
use crate::programs::Programs;
use crate::project_rpcs::plan_program;
use crate::run_stream::run_program;
use crate::wire_diagnostics::diagnostics;
use crate::{Code, ConnectError, Sink};

/// Why a `Run` of a program refuses `failed`.
const FAILED_WITH_PROGRAM: &str = "`failed` reruns the tests that failed in the project's last run, which a program's \
     overlay may not have; it cannot be used with `program`: select the tests by `selection` instead";

/// Registers the SDK's RPCs over one session's programs, whose owner runs on `runtime`, `Run`
/// in place of the Connect one.
pub fn register(rpcs: Rpcs, (runtime, callbacks): (&Handle, Callbacks)) -> Rpcs {
    let programs = Programs::spawn(runtime);
    let (compiled, exported, released, planned) =
        (programs.clone(), programs.clone(), programs.clone(), programs.clone());
    let ran = programs;
    rpcs.unary("Compile", move |api, request| compile(api, request, compiled.clone()))
        .unary("Plan", move |api, request| plan(api, request, planned.clone()))
        .unary("Export", move |api, request| export(api, request, exported.clone()))
        .unary("Release", move |_, request| release(request, released.clone()))
        .server_stream("Run", move |api, request, sink| run(api, (request, sink), (ran.clone(), callbacks.clone())))
}

/// `Compile`: the overlay compiled as `Check` compiles it, its program kept when the compile
/// found no error, in place of every unpinned one (D1046). A pin past [`crate::programs::MOST_PINNED`]
/// gives no handle and a notice, with the diagnostics.
async fn compile(
    api: Arc<EngineApi>,
    request: wire::CompileRequest,
    programs: Programs,
) -> Result<wire::CompileResponse, ConnectError> {
    let overlay = request.overlay.into_iter().collect();
    let compiled = api.blocking(move |engine| engine.compile(&overlay)).await?;
    let mut report = compiled.report;
    let program = match compiled.program {
        Some(program) => handle_or_notice(programs.keep(program, request.pin).await, &mut report.notices)?,
        None => String::new(),
    };
    let checked = u32::try_from(report.checked).unwrap_or(u32::MAX);
    Ok(wire::CompileResponse { program, diagnostics: diagnostics(&report), checked, notices: report.notices })
}

/// The handle `kept` gives; when every pin is taken, none, its reason added to `notices`, so the
/// compile's diagnostics still reach the SDK (#166).
fn handle_or_notice(kept: Result<String, ConnectError>, notices: &mut Vec<String>) -> Result<String, ConnectError> {
    match kept {
        Err(full) if full.code == Code::ResourceExhausted => {
            notices.push(full.message);
            Ok(String::new())
        }
        other => other,
    }
}

/// `Export`: each overlay file of the handle's program in the house style, less what only the
/// SDK's runner can run, which it lists (D1075).
async fn export(
    api: Arc<EngineApi>,
    request: wire::ExportRequest,
    programs: Programs,
) -> Result<wire::ExportResponse, ConnectError> {
    let program = programs.find(&request.program).await?;
    let export = api.blocking(move |engine| engine.export(&program)).await?;
    let runner_only = export.runner_only.into_iter().map(|found| wire::RunnerOnly {
        path: found.path,
        test: found.test,
        callbacks: found.callbacks,
    });
    Ok(wire::ExportResponse { files: export.files.into_iter().collect(), runner_only: runner_only.collect() })
}

/// `Plan`: the handle's program planned, or the files on disk without one (D1076).
async fn plan(
    api: Arc<EngineApi>,
    request: wire::PlanRequest,
    programs: Programs,
) -> Result<wire::PlanResponse, ConnectError> {
    let program = match request.program.as_str() {
        "" => None,
        handle => Some(programs.find(handle).await?),
    };
    plan_program(api, (request, program)).await
}

/// `Release`: the handle dropped.
async fn release(request: wire::ReleaseRequest, programs: Programs) -> Result<wire::ReleaseResponse, ConnectError> {
    programs.release(&request.program).await.map(|()| wire::ReleaseResponse {})
}

/// `Run` of the handle's program, or of the files on disk when the request names none. A
/// program's run refuses `failed`, whose IDs come from the last run of the files on disk, which
/// the program's overlay may not have (D1046).
async fn run(
    api: Arc<EngineApi>,
    (request, sink): (wire::RunRequest, Sink<wire::RunResponse>),
    (programs, callbacks): (Programs, Callbacks),
) -> Result<(), ConnectError> {
    let program = match request.program.as_str() {
        "" => None,
        _ if request.failed => return Err(ConnectError::new(Code::InvalidArgument, FAILED_WITH_PROGRAM)),
        handle => Some(programs.find(handle).await?.calling(callbacks)),
    };
    run_program(api, (request, program), sink).await
}

#[cfg(test)]
#[path = "sdk_rpcs_tests.rs"]
mod tests;
