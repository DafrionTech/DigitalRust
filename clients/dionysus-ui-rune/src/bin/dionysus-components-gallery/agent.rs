//! What an agent does, and what it asks: tool calls, thinking, decisions.

use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::{Decision, DecisionInbox, DecisionInboxState, ThinkingLoader, ThinkingState, ToolCall, ToolCallCard, ToolCallGroup, ToolGroup, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx, col, row};

pub const ITEMS: &[Item] = &[
    Item { slug: "tool-call-card", name: "Tool call card", draw: tool_calls },
    Item { slug: "thinking-loader", name: "Thinking loader", draw: thinking },
    Item { slug: "decision-inbox", name: "Decision inbox", draw: decisions },
];

pub struct Demo {
    group: ToolGroup,
    call: ToolCall,
    thinking: ThinkingState,
    small: ThinkingState,
    thought: ThinkingState,
    inbox: DecisionInboxState,
}

impl Default for Demo {
    fn default() -> Demo {
        let mut failed = ToolCall::running("fetch_page", "Reading the supplier's price list").icon(&icons::PAGE).args(r#"{"url":"https://example.com/prices","timeout":8}"#);
        failed.fail("Request timed out after 8s. example.com didn't respond.", 0.0);
        let mut done = ToolCall::finished("search_web", "Searched the web for 'pump prices 2026'", 1.5, r#"{"results":[{"title":"Pump prices, spring 2026","url":"https://example.com/pumps","score":0.92},{"title":"Seals and gaskets","url":"https://example.com/seals","score":0.71}],"total":2}"#).icon(&icons::SEARCH).args(r#"{"query":"pump prices 2026","limit":2}"#);
        done.set_open(true);
        let mut group = ToolGroup::new(vec![ToolCall::finished("search_web", "Searched the web for 'pump prices 2026'", 1.5, "2 results").icon(&icons::SEARCH), failed, ToolCall::running("read_twin", "Reading the pump's maintenance history")]);
        group.open = true;
        let mut inbox = DecisionInboxState::new([
            Decision::new("roll-out", "Roll out the new onboarding to everyone?", "Test won with +8% activation · 2 weeks of data", "Roll out", "Keep testing"),
            Decision::new("renew", "Renew the design team's licences?", "12 seats · $1,800 per year · renews in 5 days", "Renew", "Change seats"),
            Decision::new("access", "Give the night shift access to pump 4?", "Requested by the site lead", "Allow", "Deny"),
        ]);
        inbox.fold("access");
        Demo { group, call: done, thinking: ThinkingState::new(["Thinking", "Searching the web", "Reading sources", "Writing response"]).looped(), small: ThinkingState::new(["Reading the twin", "Comparing versions"]).looped(), thought: ThinkingState::finished(6), inbox }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        // `|`, so every one of them is told the time.
        self.group.poll(now, tx) | self.call.poll(now, tx) | self.thinking.poll(now, tx) | self.small.poll(now, tx) | self.inbox.poll(now, tx)
    }
}

fn tool_calls(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.agent;
    let group = ToolCallGroup::new("group", &d.group, |s: &mut Gallery| &mut s.agent.group).style(s.style).on_retry(|s, i, tx| s.agent.group.call_mut(i).into_iter().for_each(|c| c.restart(tx.clock()))).build(k);
    states(k, [state(k, "A group: done, failed and running", group), state(k, "Open, with arguments and result", ToolCallCard::new("call", &d.call, |s: &mut Gallery| &mut s.agent.call).style(s.style).build(k))])
}

fn thinking(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.agent;
    let line = |e: El| row().child(e);
    states(
        k,
        [
            state(k, "Walking through its phases", line(ThinkingLoader::new("a", &d.thinking).build(k))),
            state(k, "Small", line(ThinkingLoader::new("b", &d.small).small().build(k))),
            state(k, "Plain, inside a reply", line(ThinkingLoader::new("c", &d.thinking).plain().build(k))),
            state(k, "Finished", line(ThinkingLoader::new("d", &d.thought).build(k))),
        ],
    )
}

fn decisions(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let empty = col().w_full().child(DecisionInbox::new("empty", EMPTY, |s: &mut Gallery| &mut s.agent.inbox).style(s.style).build(k));
    states(k, [state(k, "Two open, one folded", DecisionInbox::new("inbox", &s.agent.inbox, |s: &mut Gallery| &mut s.agent.inbox).style(s.style).build(k)), state(k, "Nothing waits", empty)])
}

static EMPTY: &DecisionInboxState = &DecisionInboxState::EMPTY;
