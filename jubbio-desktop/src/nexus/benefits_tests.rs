use super::*;
use serde_json::json;

fn plans() -> Vec<SubscriptionPlan> {
    let features = json!({
        "badge": true, "customTheme": true, "profileTheme": true, "uploadLimit": "500MB",
        "maxGuilds": 200, "maxOwnedGuilds": 50, "maxDMs": 300, "maxMessageLength": 4000,
        "animatedAvatar": true, "profileBanner": true, "serverProfile": true,
        "crossGuildEmoji": true, "fuelAmount": 10, "nameStyles": 19,
        "screenShareQuality": "4K · 60 FPS", "cameraQuality": "1080p · 30 FPS",
        "createdStickerPacks": 60, "installedStickerPacks": 60, "stickersPerPack": 60,
        "personalStickers": 3600, "nexusStickers": true, "companionDiscountPercent": 20,
        "exclusiveCompanionItems": true, "emojiSlots": 250, "other": true,
    });
    let response: subscriptions::GetPlansResponse = serde_json::from_value(json!({"plans":[
        {"id":1, "name":"Free", "slug":"free", "is_active":true, "features":{"maxMessageLength":2000, "profileBanner":false, "fuelAmount":0, "uploadLimit":"25MB"}},
        {"id":6, "name":"Nexus", "slug":"nexus-quarterly", "is_active":true, "price":279, "interval":"MONTHLY", "interval_count":3, "monthly_price":93},
        {"id":2, "name":"Nexus", "slug":"nexus-monthly", "is_active":true, "price":99, "interval":"MONTHLY",
         "features":features, "exclusive_items":[{"id":"pilot-cap","price":48,"characters":["Fasul","Topalak"]}]},
        {"id":3, "name":"Nexus", "slug":"nexus-yearly", "is_active":true, "interval":"YEARLY", "price":999, "monthly_price":83.25},
        {"id":4, "name":"Nexus Gift", "slug":"nexus-monthly-gift", "is_active":true}
    ]})).unwrap();
    group_plans(&response.plans)
}

#[test]
fn catalog_retains_all_perks_and_prices_but_not_guild_slots() {
    let plans = plans();
    assert_eq!(plans.len(), 2);
    let plan = &plans[1];
    assert_eq!(plan.features.len(), 23);
    assert_eq!(plan.features.first().unwrap().key, "badge");
    assert!(plan.features.iter().all(|f| crate::i18n::lookup(&f.label).is_some()));
    assert!(!plan.features.iter().any(|f| f.key == "emojiSlots" || f.key == "other"));
    assert_eq!(plan.exclusive_items[0].price, 48);
    assert_eq!(plan.exclusive_items[0].characters, ["Fasul", "Topalak"]);
    assert_eq!(pricing_for_months(plan, 12).unwrap().monthly_price, Some(8325));
    assert!(pricing_for_months(plan, 3).unwrap().is_onetime);
    assert!(!pricing_for_months(plan, 1).unwrap().is_onetime);
    assert_eq!(plans[0].features.len(), 4);
    assert!(plans[0]
        .features
        .iter()
        .any(|f| f.key == "profileBanner" && f.value == FeatureValue::Bool(false)));
}

#[test]
fn gifts_and_early_status_keep_the_same_membership() {
    let plans = plans();
    for (id, slug, months) in [
        (2, "nexus-monthly", 1),
        (4, "nexus-monthly-gift", 1),
        (5, "nexus-yearly-gift", 12),
    ] {
        let raw = json!({"id":44, "status":"active", "source":"gift_purchase", "auto_renew":false,
            "current_period_start":"2026-12-10", "current_period_end":"2027-01-10",
            "plan":{"id":id,"slug":slug,"name":"Nexus Gift"}});
        assert!(HomeView::nexus_active(Some(&raw)));
        let early = stored_membership(Some(&raw), &[]).unwrap();
        assert_eq!(early.plan_id, "nexus");
        assert_eq!(early.auto_renew, Some(false));
        let api: subscriptions::ApiSubscription = serde_json::from_value(raw).unwrap();
        let status = serde_json::to_value(api).unwrap();
        let ready = stored_membership(Some(&status), &plans).unwrap();
        assert_eq!(ready.plan.features.len(), 23);
        assert_eq!(ready.pricing_id, early.pricing_id);
        assert!(matches!(ready.source, Some(SubSource::GiftPurchase)));
        assert_eq!(subscription_months(&ready), months);
    }
    for slug in ["free", "fuel-small-monthly", "unknown"] {
        let raw = json!({"plan":{"slug":slug, "name":"Nexus"},"status":"active"});
        assert!(!HomeView::nexus_active(Some(&raw)));
        assert!(stored_membership(Some(&raw), &plans).is_none());
    }
    let expired =
        json!({"plan":{"slug":"nexus-yearly-gift"},"status":"cancelled","currentPeriodEnd":"2020-02-01T00:00:00Z"});
    assert!(stored_membership(Some(&expired), &plans).is_none());
}

#[test]
fn cancelled_perks_last_until_the_exact_end_of_the_paid_period() {
    let now = "2026-12-20T12:00:00Z".parse::<chrono::DateTime<chrono::Utc>>().unwrap();
    assert!(period_continues("2026-12-20T15:00:01+03:00", now));
    assert!(!period_continues("2026-12-20T15:00:00+03:00", now));
    assert!(!period_continues("2026-12-20T11:59:59Z", now));
    assert!(!period_continues("", now));
}

#[test]
fn gallery_excludes_unavailable_and_personal_stickers() {
    let mut item = crate::app_api::stickers::Sticker {
        standard: true,
        nexus_only: true,
        pack_id: "mood".into(),
        ..Default::default()
    };
    assert!(shortcuts::official(&item));
    item.available = Some(false);
    assert!(!shortcuts::official(&item));
    item.available = Some(true);
    item.pack_id = "u:123".into();
    assert!(!shortcuts::official(&item));
}

struct Preview {
    plans: Vec<SubscriptionPlan>,
    compare: bool,
}

impl gpui::Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let plan = &self.plans[1];
        if self.compare {
            benefits::table(plan, Some(&self.plans[0]), Some("nexus"))
        } else {
            let (chips, hidden) = benefits::order_features(plan, true);
            assert_eq!(hidden, 19);
            chips.into_any_element()
        }
    }
}

#[gpui::test]
fn comparison_and_order_summary_fit_narrow_and_wide_windows(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    let (view, cx) = cx.add_window_view(|_, _| Preview {
        plans: plans(),
        compare: true,
    });
    for (width, compare) in [(320., true), (960., true), (420., false)] {
        cx.simulate_resize(gpui::size(px(width), px(5600.)));
        view.update(cx, |v, cx| {
            v.compare = compare;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        let mut bottom = px(0.);
        let column = if compare {
            let col = cx.debug_bounds("nexus-column").unwrap();
            assert!((f32::from(col.size.width) - (width * 0.27).min(170.0)).abs() <= 1.);
            let heading = cx.debug_bounds("nexus-paid-heading").unwrap();
            let free = cx.debug_bounds("nexus-free-heading").unwrap();
            assert!((f32::from(heading.origin.x - col.origin.x)).abs() <= 1.);
            assert!(free.right() <= heading.origin.x + px(1.));
            bottom = heading.bottom();
            Some(col)
        } else {
            None
        };
        for key in benefits::GROUPS.iter().flat_map(|group| group.keys.iter().copied()) {
            let bounds = cx.debug_bounds(key).unwrap_or_else(|| panic!("missing {key}"));
            assert!(
                (!compare || bounds.origin.y >= bottom) && bounds.size.height > px(10.),
                "{key} at {width}: {bounds:?}"
            );
            assert!(
                bounds.origin.x >= px(0.) && bounds.right() <= px(width + 1.),
                "{key} at {width}: {bounds:?}"
            );
            bottom = bounds.bottom();
        }
        if let Some(col) = column {
            for key in [
                "nexus-paid-badge",
                "nexus-paid-screenShareQuality",
                "nexus-paid-exclusiveCompanionItems",
            ] {
                let paid = cx.debug_bounds(key).unwrap();
                assert!(
                    paid.origin.x >= col.origin.x - px(1.) && paid.right() <= col.right() + px(1.),
                    "{key} outside column {col:?}: {paid:?}"
                );
            }
        }
    }
}
