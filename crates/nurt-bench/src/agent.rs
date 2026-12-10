// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::agent
// Responsibility:   The agent loop of the benchmark, identical in every condition.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-29
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The agent loop of the benchmark, identical in every condition.
//!
//! The loop sends the conversation to the model, executes the requested
//! tool calls in order and returns their results, until the model answers
//! without a tool call or a limit is reached.

use std::time::{Duration, Instant};

use crate::error::Result;
use crate::model::{ChatRequest, Message, ModelClient, Part, Role, ToolSpec};
use crate::protocol::clip;
use crate::runlog::{Event, GroupEvent, ModelEvent, Outcome, Tokens, ToolEvent};
use crate::task::Limits;
use crate::tool::ToolExecutor;

/// Inputs of one run of the loop.
#[derive(Debug, Clone, Copy)]
pub struct AgentSetup<'a> {
    /// System message.
    pub system: &'a str,
    /// The tool.
    pub tool: &'a ToolSpec,
    /// Task description, the first user message.
    pub task: &'a str,
    /// Limits of the run.
    pub limits: Limits,
    /// Seed passed to the model.
    pub seed: u64,
    /// Largest number of characters of a tool result shown to the model.
    pub max_output_chars: usize,
}

/// Result of the loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentResult {
    /// How the loop ended.
    pub outcome: Outcome,
    /// Model calls.
    pub steps: u32,
    /// Tool calls.
    pub tool_calls: u32,
    /// Token totals.
    pub tokens: Tokens,
    /// Wall clock time in milliseconds.
    pub wall_ms: u64,
    /// Text of the last model response.
    pub answer: String,
    /// Failure of a run with outcome [`Outcome::Error`].
    pub error: Option<String>,
}

/// Longest time of one tool call; a call that hangs must not use the whole
/// time of the run, so that the model can still react to it.
pub const TOOL_CALL_LIMIT: Duration = Duration::from_secs(120);

/// Time limit of a tool call when `remaining` of the run is left.
fn tool_call_limit(remaining: Duration) -> Duration {
    remaining.min(TOOL_CALL_LIMIT)
}

/// Converts the duration into milliseconds.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// State of a running loop.
struct Loop<'a, 'b> {
    setup: AgentSetup<'a>,
    model: &'b mut dyn ModelClient,
    tool: &'b mut dyn ToolExecutor,
    log: &'b mut dyn FnMut(Event) -> Result<()>,
    started: Instant,
    limit: Duration,
    result: AgentResult,
}

impl Loop<'_, '_> {
    /// Returns the time that remains of the limit.
    fn remaining(&self) -> Duration {
        self.limit.saturating_sub(self.started.elapsed())
    }

    /// Records the failure with the message.
    fn fail(&mut self, message: String) {
        self.result.outcome = Outcome::Error;
        self.result.error = Some(message);
    }

    /// Executes the tool calls of one response; returns `false` when the
    /// run must stop.
    fn execute(
        &mut self,
        step: u32,
        calls: &[crate::model::ToolCall],
        messages: &mut Vec<Message>,
    ) -> Result<bool> {
        let mut results = Vec::new();
        for call in calls {
            if self.remaining().is_zero() {
                self.result.outcome = Outcome::TimeLimit;
                return Ok(false);
            }
            let called = Instant::now();
            let outcome = match self
                .tool
                .call(&call.input, tool_call_limit(self.remaining()))
            {
                Ok(outcome) => outcome,
                Err(error) => {
                    self.fail(error.to_string());
                    return Ok(false);
                }
            };
            let mut output = clip(&outcome.output, self.setup.max_output_chars);
            for (group, text) in &outcome.loaded_groups {
                output.push_str(&format!("\n\n[description of the group {group}]\n{text}"));
                let tokens = self.model.count_tokens(text).unwrap_or(None);
                (self.log)(Event::Group(GroupEvent {
                    step,
                    group: group.clone(),
                    chars: u64::try_from(text.chars().count()).unwrap_or(u64::MAX),
                    tokens,
                }))?;
            }
            // Only the call of the model counts: the `check` before a `run` with groups on demand stays out so that the conditions remain comparable.
            self.result.tool_calls += 1;
            (self.log)(Event::Tool(Box::new(ToolEvent {
                step,
                call_id: call.id.clone(),
                t_ms: millis(self.started.elapsed()),
                duration_ms: millis(called.elapsed()),
                input: call.input.clone(),
                output: output.clone(),
                is_error: outcome.is_error,
                exit: outcome.exit,
                timed_out: outcome.timed_out,
                nurt: outcome.nurt,
            })))?;
            results.push(Part::ToolResult {
                id: call.id.clone(),
                output,
                is_error: outcome.is_error,
            });
        }
        messages.push(Message {
            role: Role::User,
            parts: results,
        });
        Ok(true)
    }

    /// Runs the agent loop and returns its result.
    fn run(mut self) -> Result<AgentResult> {
        let mut messages = vec![Message::user_text(self.setup.task)];
        for step in 1..=self.setup.limits.steps {
            if self.remaining().is_zero() {
                self.result.outcome = Outcome::TimeLimit;
                break;
            }
            let request = ChatRequest {
                system: self.setup.system,
                tool: self.setup.tool,
                messages: &messages,
                seed: self.setup.seed,
            };
            let called = Instant::now();
            self.model.set_time_limit(self.remaining());
            let response = match self.model.complete(&request) {
                Ok(response) => response,
                Err(error) => {
                    if self.remaining().is_zero() {
                        self.result.outcome = Outcome::TimeLimit;
                    } else {
                        self.fail(error.to_string());
                    }
                    break;
                }
            };
            self.result.steps = step;
            self.result.tokens.input += response.usage.input;
            self.result.tokens.output += response.usage.output;
            self.result.answer.clone_from(&response.text);
            (self.log)(Event::Model(Box::new(ModelEvent {
                step,
                t_ms: millis(self.started.elapsed()),
                latency_ms: millis(called.elapsed()),
                response: response.clone(),
            })))?;
            messages.push(response.to_message());
            if response.tool_calls.is_empty() {
                self.result.outcome = Outcome::Answered;
                break;
            }
            if !self.execute(step, &response.tool_calls, &mut messages)? {
                break;
            }
            if step == self.setup.limits.steps {
                self.result.outcome = Outcome::StepLimit;
            }
        }
        self.result.wall_ms = millis(self.started.elapsed());
        Ok(self.result)
    }
}

/// Runs the agent loop and reports every model call, tool call and loaded
/// group description to `log`.
///
/// Failures of the provider or of the tool executor end the loop with
/// [`Outcome::Error`].
///
/// # Errors
///
/// Returns an error only when `log` fails.
pub fn run_agent(
    setup: AgentSetup<'_>,
    model: &mut dyn ModelClient,
    tool: &mut dyn ToolExecutor,
    log: &mut dyn FnMut(Event) -> Result<()>,
) -> Result<AgentResult> {
    Loop {
        setup,
        model,
        tool,
        log,
        started: Instant::now(),
        limit: Duration::from_secs(u64::from(setup.limits.seconds)),
        result: AgentResult {
            outcome: Outcome::StepLimit,
            steps: 0,
            tool_calls: 0,
            tokens: Tokens::default(),
            wall_ms: 0,
            answer: String::new(),
            error: None,
        },
    }
    .run()
}

#[cfg(test)]
#[path = "tests/agent.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
