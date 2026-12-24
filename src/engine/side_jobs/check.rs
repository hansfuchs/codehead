//! `codehead side-jobs [--check]`: the runner of each side job; `--check` runs 1 small call each. Exit 1: a job failed.

use serde_json::json;

use super::{Ask, Job, Runner};

const JOBS: [Job; 5] = [Job::Review, Job::Classify, Job::Commit, Job::Handoff, Job::Workers];

pub(crate) fn run(args: &[String]) -> ! {
    let check = args.iter().any(|arg| arg == "--check");
    let dir = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let mut failed = 0;

    for job in JOBS {
        let line = match super::runner(job) {
            Ok(None) => "off".to_string(),
            Ok(Some(runner)) if check => match call(job, &runner, &dir) {
                Ok(note) => format!("{} · ok: {note}", runner.label()),
                Err(error) => {
                    failed += 1;
                    format!("{} · FAIL: {error}", runner.label())
                }
            },
            Ok(Some(runner)) => runner.label(),
            Err(error) => {
                failed += 1;
                format!("FAIL: {error}")
            }
        };

        println!("{:<9}{line}", job.key());
    }

    println!("a job with 0 setting: in a thread it runs on the lead agent's harness and account");

    std::process::exit(i32::from(failed > 0))
}

/// 1 small call of JOB on RUNNER in DIR: the shape the job needs (structured or text).
fn call(job: Job, runner: &Runner, dir: &std::path::Path) -> Result<String, String> {
    if job == Job::Workers && !runner.has_tools() {
        return Ok("skipped: an api: runner reads 0 files".into());
    }

    let schema = json!({
        "type": "object",
        "properties": {"answer": {"type": "string"}},
        "required": ["answer"]
    });
    let structured = matches!(job, Job::Review | Job::Classify | Job::Workers);
    let answer = super::ask(
        runner,
        &Ask {
            dir,
            system: "You answer in 1 short line.",
            prompt: "Say ok.",
            schema: structured.then_some(&schema),
            tools: false,
        },
    )?;

    match answer.data {
        Some(data) if data["answer"].is_string() => Ok(format!("answer {}", data["answer"])),
        Some(data) => Err(format!("0 `answer` in {data}")),
        None => Ok(answer
            .text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(60)
            .collect()),
    }
}
