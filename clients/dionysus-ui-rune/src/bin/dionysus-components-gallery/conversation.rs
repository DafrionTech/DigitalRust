//! Around a message: its actions, reactions, ratings, comments, a drafted email.

use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::{
    CommentThread, CommentThreadState, Contact, EmailDraft, EmailDraftState, EmailRecord, MessageAction, MessageActions, MessageActionsState, Moment, RatingSize, Reaction, ReactionBar, ReactionBarState, StarRating, StarRatingState, ThreadAuthor, ThreadMessage, ThumbRating, ThumbRatingState, Tone, Vote, message_text,
    reading_time, small, stars_shown, thumbs_shown, ui,
};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx, col, row, text};

pub const ITEMS: &[Item] = &[
    Item { slug: "message-actions", name: "Message actions", draw: message_actions },
    Item { slug: "reaction-bar", name: "Reaction bar", draw: reactions },
    Item { slug: "rating", name: "Rating", draw: ratings },
    Item { slug: "comment-thread", name: "Comment thread", draw: comments },
    Item { slug: "email-draft", name: "Email draft", draw: emails },
];

const ANSWERS: [&str; 3] = [
    "Pump 4 is due for new seals in the first week of June. Its last three intervals were 14, 13 and 11 months, so the next one is likely to be shorter.",
    "Plan new seals for pump 4 in early June.",
    "Pump 4 needs new seals in early June. The interval has shrunk from 14 to 11 months over three services, which points at the shaft alignment. Check that before you fit the new seals, or the next set will wear just as fast.",
];

pub struct Demo {
    answer: MessageActionsState,
    writing: Moment,
    asked: MessageActionsState,
    plain: MessageActionsState,
    reactions: ReactionBarState,
    fresh: ReactionBarState,
    stars: StarRatingState,
    large: StarRatingState,
    off: StarRatingState,
    thumbs: ThumbRatingState,
    named: ThumbRatingState,
    thread: CommentThreadState,
    answers: Moment,
    short: CommentThreadState,
    email: EmailDraftState,
    editing: EmailDraftState,
    sent: EmailDraftState,
    nobody: EmailDraftState,
    leaves: Moment,
}

impl Default for Demo {
    fn default() -> Demo {
        let mut asked = MessageActionsState::new(1);
        asked.set_vote(Some(Vote::Down));
        let mut plain = MessageActionsState::new(12);
        plain.show_version(4);
        plain.set_vote(Some(Vote::Up));
        plain.set_speaking(true);
        let (sam, ada, aide) = (ThreadAuthor::person("Sam Reed"), ThreadAuthor::person("Ada Moreau"), ThreadAuthor::assistant("Aide"));
        let mut thread = CommentThreadState::new(
            sam.clone(),
            [
                ThreadMessage::new("ask", ada.clone(), -7200.0, "/edit Move the seal change to June and tell the night shift. The supplier can only deliver after the 28th."),
                ThreadMessage::new("done", aide.clone(), -6900.0, "Done. Both dates moved, and the night shift has the new plan.").status("Changed 3 dates in the plan", &["Seal change: 3 June, 07:00", "Alignment check: 2 June, 14:00", "The report for the site lead follows two days later, on 5 June, once the pump has run for a full shift"]),
                ThreadMessage::new("thanks", sam.clone(), -240.0, "Thanks."),
            ],
        )
        .assistant(aide);
        thread.toggle("done");
        let short = CommentThreadState::new(sam, [ThreadMessage::new("only", ada, 0.0, "Is this still the right pump?")]);
        let contacts = || [Contact::new("Jonas Weber", "jonas@northwind.example"), Contact::new("Lena Hart", "lena@northwind.example"), Contact::new("Finance team", "billing@northwind.example")];
        let tones = || {
            [
                Tone::new("Friendly", "Hi {first}, a heads-up that your maintenance plan renews on October 9 for $8,900 a year. If you'd like to add a site or switch to monthly billing, you can review the quote here:"),
                Tone::new("Short", "Hi {first}, your maintenance plan renews on October 9 ($8,900 a year). Quote for changes:"),
                Tone::new("Formal", "Dear {name}, this is a reminder that your maintenance plan is due to renew on October 9 at $8,900 per year. Should you wish to change it, please review the attached quote:"),
            ]
        };
        let email = || EmailDraftState::new(contacts(), tones()).attachment("Renewal-quote.pdf").link("Review quote", "https://example.com/quote");
        let (mut editing, mut sent) = (email(), email());
        editing.edit();
        sent.sent();
        Demo {
            answer: MessageActionsState::new(2),
            writing: Moment::default(),
            asked,
            plain,
            reactions: ReactionBarState::new([(Reaction::Like, 1283, true), (Reaction::Comment, 48, false), (Reaction::Repost, 999, false), (Reaction::Share, 12_400, false)]),
            fresh: ReactionBarState::new([(Reaction::Like, 0, false), (Reaction::Comment, 0, false), (Reaction::Share, 0, false)]),
            stars: StarRatingState::new(Some(3)),
            large: StarRatingState::default(),
            off: StarRatingState::new(Some(4)),
            thumbs: ThumbRatingState::new(Some(Vote::Up)),
            named: ThumbRatingState::default(),
            thread,
            answers: Moment::default(),
            short,
            email: email(),
            editing,
            sent,
            nobody: EmailDraftState::new([], tones()),
            leaves: Moment::default(),
        }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let written = self.writing.poll(now, tx);
        if written {
            self.answer.add_version();
        }
        let answered = self.answers.poll(now, tx);
        if answered {
            let n = self.thread.messages().len();
            self.thread.push(ThreadMessage::new(&format!("answer-{n}"), ThreadAuthor::assistant("Aide"), now, "Noted. I'll keep the plan as it is and tell you if the delivery slips."));
        }
        let left = self.leaves.poll(now, tx);
        if left {
            self.email.sent();
        }
        // `|`, so every one of them is told the time.
        written | answered | left | self.answer.poll(now, tx) | self.asked.poll(now, tx) | self.plain.poll(now, tx) | self.thread.poll(now, tx) | self.short.poll(now, tx)
    }
}

fn message_actions(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.conversation;
    let answer = ANSWERS[d.answer.version() % ANSWERS.len()];
    let message = |key: &str, version: usize, words: &str| message_text(k, key, version, text(words.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap());
    let bar = MessageActions::new("answer", answer, &d.answer, |s: &mut Gallery| &mut s.conversation.answer).style(s.style).quiet().speak_for(reading_time(answer)).on_regenerate(|s, tx| {
        s.conversation.answer.set_regenerating(true);
        s.conversation.writing.start(1.4, tx);
    });
    let asked = MessageActions::new("asked", ANSWERS[1], &d.asked, |s: &mut Gallery| &mut s.conversation.asked).style(s.style);
    let plain = MessageActions::new("plain", ANSWERS[0], &d.plain, |s: &mut Gallery| &mut s.conversation.plain).style(s.style).actions(&[MessageAction::Speak, MessageAction::Feedback, MessageAction::Regenerate]);
    states(
        k,
        [
            state(k, "Quiet until the pointer is on the message", col().w_full().gap(8.0).hover_group().child(message("text", d.answer.version(), answer)).child(bar.build(k))),
            state(k, "After a thumb down", col().w_full().gap(8.0).child(message("asked-text", 0, ANSWERS[1])).child(asked.build(k))),
            state(k, "Reading aloud, liked, version 5 of 12", plain.build(k)),
        ],
    )
}

fn reactions(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.conversation;
    let bar = ReactionBar::new("post", &d.reactions, |s: &mut Gallery| &mut s.conversation.reactions).style(s.style).build(k);
    let fresh = ReactionBar::new("fresh", &d.fresh, |s: &mut Gallery| &mut s.conversation.fresh).style(s.style).build(k);
    let narrow = ReactionBar::new("narrow", &d.reactions, |s: &mut Gallery| &mut s.conversation.reactions).style(s.style).build(k);
    states(k, [state(k, "Yours is lit; press to take it back", row().child(bar)), state(k, "No reactions yet", row().child(fresh)), state(k, "Where there is little room", row().w(190.0).child(narrow.max_w(190.0)))])
}

fn ratings(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.conversation;
    let line = |e: Vec<El>| row().gap(16.0).center_y().children(e);
    let shown = |v: Option<f32>, n: &str| row().gap(6.0).center_y().child(stars_shown(k, v, 5, RatingSize::Small)).child(text(n.to_owned()).font(small(400.0)).color(k.c.text_weak));
    states(
        k,
        [
            state(k, "Stars", line(vec![StarRating::new("stars", &d.stars, |s: &mut Gallery| &mut s.conversation.stars).label("Quality").build(k), StarRating::new("large", &d.large, |s: &mut Gallery| &mut s.conversation.large).size(RatingSize::Large).label("Overall").build(k)])),
            state(k, "Ten, small, always one chosen", line(vec![StarRating::new("ten", &d.stars, |s: &mut Gallery| &mut s.conversation.stars).max(10).size(RatingSize::Small).required().build(k)])),
            state(k, "Off", line(vec![StarRating::new("off", &d.off, |s: &mut Gallery| &mut s.conversation.off).disabled(true).build(k), ThumbRating::new("thumbs-off", &d.thumbs, |s: &mut Gallery| &mut s.conversation.thumbs).disabled(true).build(k)])),
            state(k, "Shown only, to the nearest half", line(vec![shown(Some(4.5), "4.5 (128)"), shown(Some(2.0), "2.0 (3)"), shown(None, "No ratings")])),
            state(k, "Thumbs", line(vec![ThumbRating::new("thumbs", &d.thumbs, |s: &mut Gallery| &mut s.conversation.thumbs).build(k), ThumbRating::new("named", &d.named, |s: &mut Gallery| &mut s.conversation.named).size(RatingSize::Large).names("Helpful", "Not helpful").build(k), thumbs_shown(k, Some(Vote::Down), RatingSize::Medium)])),
        ],
    )
}

fn comments(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.conversation;
    let thread = CommentThread::new("thread", "Seal change on pump 4", &d.thread, |s: &mut Gallery| &mut s.conversation.thread).style(s.style).on_close(|_, _| {}).on_reply(|s, _, tx| {
        s.conversation.thread.think();
        s.conversation.answers.start(1.8, tx);
    });
    let short = CommentThread::new("short", "A comment whose title is long enough to need a second line in the heading of its card", &d.short, |s: &mut Gallery| &mut s.conversation.short).style(s.style);
    states(k, [state(k, "With an assistant; reply to see it think", thread.build(k)), state(k, "People only", short.build(k))])
}

fn emails(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.conversation;
    let record = || EmailRecord { reference: "SUB-1182".into(), account: "Northwind Logistics".into(), amount: "$8,900".into(), status: "Renews in 5 days".into() };
    let email = EmailDraft::new("email", record(), &d.email, |s: &mut Gallery| &mut s.conversation.email).agent("Renewal agent").style(s.style).on_send(|s, _, tx| s.conversation.leaves.start(1.2, tx)).on_undo(|_, _| {});
    let editing = EmailDraft::new("editing", record(), &d.editing, |s: &mut Gallery| &mut s.conversation.editing).agent("Renewal agent").style(s.style);
    let sent = EmailDraft::new("sent", record(), &d.sent, |s: &mut Gallery| &mut s.conversation.sent).agent("Renewal agent").style(s.style).on_undo(|_, _| {});
    let nobody = EmailDraft::new("nobody", EmailRecord { status: String::new(), ..record() }, &d.nobody, |s: &mut Gallery| &mut s.conversation.nobody).agent("Renewal agent").style(s.style);
    states(k, [state(k, "Ready for review", email.build(k, layer)), state(k, "Being edited", editing.build(k, layer)), state(k, "Sent", sent.build(k, layer)), state(k, "No recipient, and little room", row().w(360.0).child(nobody.build(k, layer)))])
}
