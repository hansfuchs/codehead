use super::{Ask, Kind, Out, Pending, State, TurnUse, Value, error_text, json};

impl State {
    pub(crate) fn send(&mut self, value: &Value) -> Result<(), String> {
        self.stdin
            .send(value.to_string())
            .map_err(|_| "codex stdin closed".to_string())
    }
    pub(crate) fn request(&mut self, method: &str, params: &Value, why: Pending) -> Result<(), String> {
        self.next += 1;
        let id = self.next;

        self.pending.insert(id, why);
        self.send(&json!({"id": id, "method": method, "params": params}))
    }
    pub(crate) fn out(&self, output: Out) {
        let _ = self.tx.send((self.name.clone(), output));
    }
    /// The running turn's tokens: the thread total since the turn's start.
    pub(crate) fn turn_use(&self) -> TurnUse {
        TurnUse {
            ctx: self.ctx,
            ..without(self.total, self.base.unwrap_or(self.total))
        }
    }
    pub(crate) fn stop_turn(&mut self, turn: &str) -> Result<(), String> {
        let params = json!({"threadId": self.thread, "turnId": turn});

        self.request("turn/interrupt", &params, Pending::Interrupt)
    }
    /// The running turn has its id. A stop that waited for it goes out now.
    pub(crate) fn turn_known(&mut self, turn: &str) -> Result<(), String> {
        self.turn = Some(turn.to_string());

        if std::mem::take(&mut self.stop) {
            self.stop_turn(turn)
        } else {
            Ok(())
        }
    }
    /// The next queued prompt, when the thread is up and idle.
    pub(crate) fn pump(&mut self) -> Result<(), String> {
        if self.busy {
            return Ok(());
        }

        let Some(tid) = self.thread.clone() else { return Ok(()) };

        let Some(text) = self.queue.pop_front() else {
            return Ok(());
        };

        self.busy = true;
        self.base = self.base.map(|_| self.total);

        let mut params = json!({"threadId": tid, "input": [{"type": "text", "text": text, "text_elements": []}]});

        if let Some(effort) = &self.setup.effort {
            params["effort"] = json!(effort);
        }

        self.request("turn/start", &params, Pending::Turn)
    }
    pub(crate) fn reply(&mut self, why: Pending, value: &Value) -> Result<(), String> {
        let err = value.get("error").map(error_text);
        let result = &value["result"];

        match why {
            Pending::Init => {
                initialize_thread(err.as_deref(), self)?;
            }
            Pending::Start | Pending::Resume => {
                establish_thread(why, err.as_deref(), result, self)?;
            }
            Pending::Turn => {
                handle_turn(err.as_deref(), result, self)?;
            }
            Pending::Interrupt => {
                report_interrupt_error(err, self);
            }
            Pending::Compact => report_compact_error(err, self),
            // an API key login: 0 plan windows, 0 report
            Pending::RateLimits if err.is_none() => self.rate_limits(&result["rateLimits"]),
            Pending::RateLimits => {}
        }

        Ok(())
    }

    pub(crate) fn incoming(&mut self, value: &Value) -> Result<(), String> {
        let method = value["method"].as_str();
        let Some(method) = method else {
            // a reply to 1 of our requests
            return receive_reply(value, self);
        };

        if let Some(rpc) = value.get("id") {
            self.ask(method, rpc.clone(), &value["params"])
        } else {
            self.notify(method, &value["params"]);
            Ok(())
        }
    }
    /// The answer to ask ID: ALLOW, with INPUT (a question's `answers`: text → answer).
    pub(crate) fn answer(&mut self, id: &str, allow: bool, input: &Value) -> Result<(), String> {
        let (rpc, kind) = self.asks.remove(id).ok_or_else(|| format!("no open ask {id}"))?;

        let result = match kind {
            Ask::Command | Ask::FileChange => json!({"decision": if allow { "accept" } else { "decline" }}),
            Ask::Elicitation if allow => json!({"action": "accept", "content": {}}),
            Ask::Elicitation => json!({"action": "decline"}),
            Ask::Questions(ids) => question_answers(allow, input, ids),
        };

        self.send(&json!({"id": rpc, "result": result}))
    }
}

/// The tokens of ALL without those of PART.
pub(super) fn without(all: TurnUse, part: TurnUse) -> TurnUse {
    TurnUse {
        input: all.input.saturating_sub(part.input),
        output: all.output.saturating_sub(part.output),
        cache_read: all.cache_read.saturating_sub(part.cache_read),
        cache_write: all.cache_write.saturating_sub(part.cache_write),
        ctx: 0,
    }
}

fn question_answers(allow: bool, input: &Value, ids: Vec<(String, String)>) -> Value {
    let mut answers = serde_json::Map::new();

    for (text, qid) in ids {
        if let Some(answer) = input["answers"][&text].as_str().filter(|_| allow) {
            answers.insert(qid, json!({"answers": [answer]}));
        }
    }

    json!({"answers": answers})
}

/// Params of `thread/start`, `thread/resume`, `thread/fork`.
fn thread_params(state: &State) -> Value {
    let mut params = json!({
        "cwd": state.setup.cwd,
        "approvalPolicy": "untrusted",
        "sandbox": state.setup.sandbox,
        "developerInstructions": state.setup.instructions,
        "config": state.setup.config,
    });

    if let Some(model) = &state.setup.model {
        params["model"] = json!(model);
    }

    params
}

fn report_compact_error(err: Option<String>, state: &mut State) {
    if let Some(note) = err {
        state.out(Out::Event(Kind::Compact {
            how: "failed".into(),
            before: 0,
            after: 0,
            note,
        }));
    }
}

fn report_interrupt_error(err: Option<String>, state: &mut State) {
    if let Some(error) = err {
        state.out(Out::Event(Kind::Error {
            message: format!("interrupt: {error}"),
        }));
    }
}

fn handle_turn(err: Option<&str>, result: &Value, state: &mut State) -> Result<(), String> {
    if let Some(error) = err {
        // 0 turn: the turn end comes from here
        state.busy = false;
        state.stop = false;
        state.turn = None;
        state.out(Out::Event(Kind::TurnEnd {
            cost: 0.0,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            ctx: state.ctx,
            window: state.window,
            ms: 0,
            error: Some(error.to_string()),
        }));

        state.pump()?;
    } else if let Some(id) = result["turn"]["id"].as_str() {
        state.turn_known(id)?;
    }

    Ok(())
}

fn request_thread_resume(mut params: Value, tid: &str, state: &mut State) -> Result<(), String> {
    params["threadId"] = json!(tid);

    let method = if state.setup.fork {
        "thread/fork"
    } else {
        "thread/resume"
    };

    state.request(method, &params, Pending::Resume)?;
    Ok(())
}

fn initialize_thread(err: Option<&str>, state: &mut State) -> Result<(), String> {
    if let Some(error) = err {
        return Err(format!("initialize: {error}"));
    }

    state.send(&json!({"method": "initialized", "params": {}}))?;

    // the plan's windows now; `account/rateLimits/updated` brings each change
    state.request(
        "account/rateLimits/read",
        &json!({"excludeResetCreditDetails": true}),
        Pending::RateLimits,
    )?;
    let params = thread_params(state);

    match state.setup.resume.clone() {
        Some(tid) => {
            request_thread_resume(params, &tid, state)?;
        }
        None => state.request("thread/start", &params, Pending::Start)?,
    }

    Ok(())
}

fn establish_thread(why: Pending, err: Option<&str>, result: &Value, state: &mut State) -> Result<(), String> {
    if let Some(error) = err {
        // the old thread is gone: a new one
        if why == Pending::Resume {
            state.setup.resume = None;
            state.out(Out::Event(Kind::Error {
                message: format!("the session did not resume ({error}): a new one, 0 history"),
            }));
            let params = thread_params(state);

            return state.request("thread/start", &params, Pending::Start);
        }

        return Err(format!("thread/start: {error}"));
    }

    let Some(tid) = result["thread"]["id"].as_str().map(String::from) else {
        return Err("thread/start: 0 thread id".into());
    };

    let model = result["model"]
        .as_str()
        .or(result["thread"]["model"].as_str())
        .unwrap_or_default()
        .to_string();

    if !model.is_empty() {
        state.model.clone_from(&model);
    }

    state.out(Out::Event(Kind::Session {
        session: tid.clone(),
        model,
    }));
    state.thread = Some(tid);

    if why == Pending::Resume {
        state.base = None;
    }

    state.pump()
}

fn receive_reply(value: &Value, state: &mut State) -> Result<(), String> {
    if let Some(id) = value["id"].as_u64()
        && let Some(why) = state.pending.remove(&id)
    {
        return state.reply(why, value);
    }

    Ok(())
}
