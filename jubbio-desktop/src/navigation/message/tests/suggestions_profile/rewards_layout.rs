//! Verify the painted HomeView, not just the presence of reward controls.
//! A zero intrinsic width used to wrap the heading and body at every glyph.
use super::*;

type Rect = gpui::Bounds<gpui::Pixels>;

fn rect(cx: &mut VisualTestContext, id: &'static str) -> Rect {
    let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("Missing {id}"));
    assert!(b.size.width > px(0.) && b.size.height > px(0.), "{id}: {b:?}");
    b
}

fn inside(parent: Rect, child: Rect, name: &str) {
    assert!(
        child.origin.x >= parent.origin.x - px(1.)
            && child.right() <= parent.right() + px(1.)
            && child.origin.y >= parent.origin.y - px(1.)
            && child.bottom() <= parent.bottom() + px(1.),
        "{name} {child:?} outside {parent:?}",
    );
}

fn hover(cx: &mut VisualTestContext, name: &'static str) {
    let before = rect(cx, name);
    let at = before.center();
    let screen = cx.update(|window, _| window.viewport_size());
    assert!(at.x > px(0.) && at.x < screen.width && at.y > px(0.) && at.y < screen.height);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    paint(cx);
    assert_eq!(before, rect(cx, name), "hover shifted {name}");
}

fn layout(cx: &mut VisualTestContext, columns: usize) {
    let scroll = rect(cx, "tasks-scroll");
    let hero = rect(cx, "tasks-hero");
    let title = rect(cx, "tasks-title");
    let accent = rect(cx, "tasks-title-accent");
    let intro = rect(cx, "tasks-intro");
    let header = rect(cx, "tasks-header");
    let panel = rect(cx, "reward-panel");
    let heading = rect(cx, "reward-heading");
    let name = rect(cx, "reward-title");
    let refresh = rect(cx, "reward-refresh");
    assert!(hero.size.height <= px(380.), "oversized hero {hero:?}");
    assert!(title.size.width > px(180.) && intro.size.width > px(180.));
    assert!(title.bottom() <= accent.top() && accent.bottom() <= intro.top());
    inside(hero, title, "title");
    inside(hero, intro, "intro");
    for action in ["tasks-hero-tasks", "tasks-hero-rewards"] {
        let button = rect(cx, action);
        inside(hero, button, action);
        assert!(button.top() >= intro.bottom() && button.size.height >= px(34.));
    }
    assert!(hero.bottom() <= header.top() && header.bottom() <= heading.top());
    assert_eq!(
        panel.size.width, header.size.width,
        "offers must use the tab bar's full width"
    );
    assert!(panel.left() >= scroll.left() && panel.right() <= scroll.right() + px(1.));
    inside(heading, name, "heading");
    inside(heading, refresh, "reload");
    assert!(name.size.width > px(130.) && name.size.height <= px(48.));
    assert!(name.right() <= refresh.left() || name.left() >= refresh.right());
    let badge = rect(cx, "reward-card-badge");
    let fuel = rect(cx, "reward-card-fuel");
    assert!(heading.bottom() < badge.top());
    if columns == 2 {
        assert_eq!(badge.top(), fuel.top());
        assert!(badge.right() < fuel.left() || badge.left() > fuel.right());
    } else {
        assert!(badge.bottom() < fuel.top());
        assert_eq!(badge.size.width, panel.size.width);
    }
    for (card_id, label_id, action_id) in [
        ("reward-card-badge", "reward-label-badge", "reward-select-badge"),
        ("reward-card-fuel", "reward-label-fuel", "reward-select-fuel"),
        (
            "reward-card-daily-streak",
            "reward-label-daily-streak",
            "reward-select-daily-streak",
        ),
    ] {
        let card = rect(cx, card_id);
        let label = rect(cx, label_id);
        let action = rect(cx, action_id);
        inside(panel, card, card_id);
        inside(card, label, label_id);
        inside(card, action, action_id);
        assert!(
            label.size.width >= px(142.) && label.size.height <= px(120.),
            "{label_id}: {label:?}"
        );
        assert!(label.bottom() <= action.top() && action.size.height >= px(28.));
    }
    let progress = rect(cx, "reward-progress-daily-streak");
    inside(rect(cx, "reward-card-daily-streak"), progress, "progress");
    assert!(progress.bottom() < rect(cx, "reward-select-daily-streak").top());
}

#[gpui::test]
fn reward_text_and_click_targets_survive_resize_hover_and_review(cx: &mut TestAppContext) {
    let server = offer_server("badge", 100, 1);
    show_rewards(cx, &server, |cx| {
        for (width, columns) in [(1408., 2), (837., 1), (620., 1)] {
            cx.simulate_resize(size(px(width), px(1900.)));
            paint(cx);
            layout(cx, columns);
            hover(cx, "reward-select-badge");
            hover(cx, "reward-refresh");
            assert_eq!(hits(&server, OFFERS), 1);
        }
        click(cx, "reward-select-badge");
        let card = rect(cx, "reward-card-badge");
        let text = rect(cx, "reward-label-badge");
        let question = rect(cx, "reward-question-badge");
        let confirm = rect(cx, "reward-confirm-badge");
        let cancel = rect(cx, "reward-cancel-badge");
        inside(card, question, "review");
        inside(card, confirm, "confirm");
        inside(card, cancel, "cancel");
        assert!(text.bottom() < question.top() && question.bottom() < confirm.top());
        assert!(
            confirm.right() <= cancel.left() || cancel.right() <= confirm.left() || confirm.bottom() <= cancel.top()
        );
        hover(cx, "reward-confirm-badge");
        click(cx, "reward-cancel-badge");
        assert_eq!(hits(&server, OFFERS), 1);
        click(cx, "reward-refresh");
        assert_eq!(hits(&server, OFFERS), 2);
        layout(cx, 1);
        click(cx, "reward-select-badge");
        click(cx, "reward-confirm-badge");
        let status = rect(cx, "reward-claimed-badge");
        inside(rect(cx, "reward-card-badge"), status, "claimed");
        assert!(rect(cx, "reward-notice").top() >= status.bottom());
        assert_eq!(hits(&server, OFFERS), 4);
    });
}

#[gpui::test]
fn reward_loading_pending_and_failure_have_bounded_rows_and_no_stale_actions(cx: &mut TestAppContext) {
    let server = offer_server("fuel", 50, 2);
    let (view, cx) = fixture(cx, &server);
    cx.simulate_resize(size(px(837.), px(1850.)));
    for case in ["rewards-loading", "rewards-error", "rewards"] {
        view.update(cx, |this, cx| {
            this.bench_offers(case, cx);
            cx.notify();
        });
        paint(cx);
        let panel = rect(cx, "reward-panel");
        match case {
            "rewards" => {
                let pending = rect(cx, "reward-pending-fuel");
                inside(rect(cx, "reward-card-fuel"), pending, "pending");
                let claimed = rect(cx, "reward-claimed-monthly");
                inside(rect(cx, "reward-card-monthly"), claimed, "claimed");
                assert!(cx.debug_bounds("reward-select-fuel").is_none());
                assert!(cx.debug_bounds("reward-loading").is_none());
                assert!(cx.debug_bounds("reward-notice").is_none());
                hover(cx, "reward-select-daily-mix");
                click(cx, "reward-select-daily-mix");
                assert!(cx.debug_bounds("reward-confirm-daily-mix").is_none());
            }
            _ => {
                let name = if case == "rewards-loading" {
                    "reward-loading"
                } else {
                    "reward-notice"
                };
                let row = rect(cx, name);
                inside(panel, row, name);
                assert!(row.size.width >= px(220.) && row.size.height <= px(96.));
                assert!(row.top() > rect(cx, "reward-heading").bottom());
                assert!(cx.debug_bounds("reward-select-badge").is_none());
                assert!(cx.debug_bounds("reward-confirm-badge").is_none());
            }
        }
    }
}
