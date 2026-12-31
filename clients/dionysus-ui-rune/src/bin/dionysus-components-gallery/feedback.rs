//! What an agent reports: changes, progress, tips, suggestions, notices.

use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::{ChangeSummary, MetricChange, Notice, NoticeArt, NotificationStack, ProgressStep, ProgressTracker, ProgressTrackerState, Recommendation, RecommendationState, Signal, SmartRecommendation, Tip, TipsPanel, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx, col, text};

pub const ITEMS: &[Item] = &[
    Item { slug: "change-summary", name: "Change summary", draw: changes },
    Item { slug: "progress-tracker", name: "Progress tracker", draw: progress },
    Item { slug: "tips-panel", name: "Tips panel", draw: tips },
    Item { slug: "smart-recommendation", name: "Smart recommendation", draw: recommendations },
    Item { slug: "notification-stack", name: "Notification stack", draw: notices },
];

pub struct Demo {
    changes: Vec<MetricChange>,
    long: Vec<MetricChange>,
    steps: ProgressTrackerState,
    tour: ProgressTrackerState,
    tips: Vec<Tip>,
    few: Vec<Tip>,
    sync: RecommendationState,
    other: RecommendationState,
    narrow: RecommendationState,
    folded: RecommendationState,
    notices: Vec<Notice>,
    grid: Vec<Notice>,
    rays: Vec<Notice>,
}

fn options() -> [Recommendation; 4] {
    [
        Recommendation::new("incremental", "Incremental sync", "Only 4% of the readings change between two runs, so moving just those takes about 20 seconds instead of 9 minutes.", Signal::Strong),
        Recommendation::new("nightly", "Nightly full copy", "Simplest to check, but the twin is up to a day behind.", Signal::Good),
        Recommendation::new("live", "Live stream", "Always up to date. The site's link dropped 14 times last week, which would leave gaps.", Signal::Weak),
        Recommendation::new("manual", "Manual export", "There is no history to judge it by yet.", Signal::None),
    ]
}

impl Default for Demo {
    fn default() -> Demo {
        let changes = vec![
            MetricChange::good("Readings", "Up 6.1% to 18.2K"),
            MetricChange::good("Failed imports", "Down 38% to 12").down(),
            MetricChange::bad("Uptime", "Down 0.4 points to 99.1%"),
            MetricChange::bad("Energy cost", "Up 11% to $4,310").up(),
            MetricChange::neutral("Connected sites", "Unchanged at 24"),
        ];
        let long = vec![MetricChange::good("Mean time between failures of the feed pumps", "Up from 112 to 164 days after the seals were replaced at the northern sites, the longest stretch since records began"), changes[4].clone()];
        let steps = |done: usize| ["Create the workspace", "Connect the first site", "Import the asset list", "Invite the maintenance team", "Set the alert limits"].into_iter().enumerate().map(move |(i, label)| {
            let s = ProgressStep::new(label, label).icon([&icons::PAGE, &icons::SEARCH, &icons::PAGE, &icons::WRENCH, &icons::RETRY][i]);
            if i < done { s.done() } else { s }
        });
        let tips = vec![
            Tip::new("search", "Search everything", "Press Ctrl K anywhere to find a site, a pump or a person.", "Try it").keys("Ctrl K").primary(),
            Tip::new("alerts", "Hear about faults first", "Get a mail when a reading leaves its limits.", "Turn on alerts").done_label("Alerts are on"),
            Tip::new("views", "Save a view", "Keep the filters you use every morning.", "Save this view"),
            Tip::new("keys", "Move faster", "Use J and K to walk through a list.", "Show all keys").keys("J").keys("K"),
            Tip::new("share", "Share a report", "Anyone in the workspace can open the link.", "Copy the link"),
            Tip::new("roles", "Give people a role", "Decide who may change limits and who only reads them.", "Open roles"),
        ];
        let few = vec![tips[1].clone(), tips[5].clone()];
        let mut other = RecommendationState::new(options());
        other.choose(2);
        let notice = |id: &str, title: &str, text: &str, badge: &str| Notice::new(id, title, text).badge(badge);
        Demo {
            changes,
            long,
            steps: ProgressTrackerState::new(steps(2)),
            tour: ProgressTrackerState::new(steps(1)).touring(1.2),
            tips,
            few,
            sync: RecommendationState::new(options()),
            other,
            narrow: RecommendationState::new(options()),
            folded: RecommendationState::new(options()).folded(),
            notices: vec![
                notice("window", "Maintenance on Sunday", "The import service is down from 02:00 to 04:00. Readings are kept on site and follow afterwards.", "Notice").link("See the plan", "https://example.com/plan"),
                notice("limits", "New limits for pump 4", "The site lead raised the bearing temperature limit to 82 °C.", "Change").art(NoticeArt::Grid).action("Review the change"),
                notice("report", "Your weekly report is ready", "24 sites, 3 open faults.", "Report").art(NoticeArt::Rays).action("Open the report"),
                notice("seat", "Two seats are free", "Invite somebody from the night shift.", "Team"),
            ],
            grid: vec![notice("limits", "New limits for pump 4", "The site lead raised the bearing temperature limit to 82 °C.", "Change").art(NoticeArt::Grid).action("Review the change")],
            rays: vec![Notice::new("report", "Your weekly report is ready", "24 sites, 3 open faults.").art(NoticeArt::Rays)],
        }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.steps.poll(now, tx) | self.tour.poll(now, tx)
    }
}

fn changes(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.feedback;
    let small = col().w(320.0).child(ChangeSummary::new("narrow", &d.changes[..2]).style(s.style).build(k));
    states(
        k,
        [
            state(k, "Good, bad and neither", ChangeSummary::new("changes", &d.changes).period("This week").style(s.style).build(k)),
            state(k, "Long words", ChangeSummary::new("long", &d.long).title("Since the last inspection").period("12 March to 4 June").icon(&icons::WRENCH).style(s.style).build(k)),
            state(k, "In a narrow place", small),
            state(k, "Nothing changed", ChangeSummary::new("none", &[]).title("No changes").period("Today").style(s.style).build(k)),
        ],
    )
}

fn progress(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.feedback;
    states(
        k,
        [
            state(k, "Two of five done", ProgressTracker::new("steps", &d.steps, |s: &mut Gallery| &mut s.feedback.steps).style(s.style).build(k)),
            state(k, "A tour, until it is touched", ProgressTracker::new("tour", &d.tour, |s: &mut Gallery| &mut s.feedback.tour).title("Take the tour").style(s.style).build(k)),
        ],
    )
}

fn tips(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.feedback;
    let few = col().w(360.0).child(TipsPanel::new("few", &d.few, |s: &mut Gallery| &mut s.feedback.few).title("In a narrow place").style(s.style).build(k));
    let panel = TipsPanel::new("tips", &d.tips, |s: &mut Gallery| &mut s.feedback.tips).style(s.style).on_close("Close", |s, _| s.feedback.tips = Demo::default().tips).build(k);
    states(k, [state(k, "Tips, with a close button that starts them over here", panel), state(k, "Two tips", few)]).max_w(760.0)
}

fn recommendations(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.feedback;
    let mut card = |key: &str, state: &RecommendationState, at: fn(&mut Gallery) -> &mut RecommendationState| SmartRecommendation::new(key, state, at).style(s.style).build(k, layer);
    let all = [
        state(k, "The recommendation", card("sync", &d.sync, |s| &mut s.feedback.sync)),
        state(k, "An alternative was picked", card("other", &d.other, |s| &mut s.feedback.other)),
        state(k, "Folded; accept it to see the way back", card("folded", &d.folded, |s| &mut s.feedback.folded)),
        state(k, "In a narrow place", col().w(300.0).child(card("narrow", &d.narrow, |s| &mut s.feedback.narrow))),
    ];
    states(k, all)
}

fn notices(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.feedback;
    let empty = d.notices.is_empty().then(|| text("All read.").color(k.c.text_weak));
    let stack = |key: &str, notices, at: fn(&mut Gallery) -> &mut Vec<Notice>| NotificationStack::new(key, notices, at).style(s.style).build(k);
    states(
        k,
        [
            state(k, "Four notices", col().w_full().child(stack("notices", &d.notices, |s| &mut s.feedback.notices)).children(empty)),
            state(k, "One, with a grid", stack("grid", &d.grid, |s| &mut s.feedback.grid)),
            state(k, "One without a label or an action", stack("rays", &d.rays, |s| &mut s.feedback.rays)),
        ],
    )
}
