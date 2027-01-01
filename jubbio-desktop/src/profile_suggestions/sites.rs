//! Public profile links use the account list. They never become OAuth credentials.
use super::*;
use crate::rest::connections::UserConnection;
use std::collections::HashSet;

pub(crate) struct PublicSite {
    provider: usize,
    url: reqwest::Url,
    verified: bool,
}

fn host(url: &reqwest::Url) -> &str {
    let domain = url.domain().unwrap_or_default();
    domain.strip_prefix("www.").unwrap_or(domain)
}

fn identity(url: &reqwest::Url) -> (String, String, Option<String>) {
    (
        host(url).to_owned(),
        url.path().trim_end_matches('/').to_owned(),
        url.query().map(str::to_owned),
    )
}

pub(super) fn public_sites(card: &Card) -> Vec<PublicSite> {
    card.raw["links"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_LINKS)
        .filter_map(|link| {
            let (provider, url, verified) = visible_site(link)?;
            let provider = PROVIDERS.iter().position(|&name| name == provider)?;
            Some(PublicSite {
                provider,
                url,
                verified,
            })
        })
        .collect()
}

fn distinct_sites(sites: Vec<PublicSite>, connections: &[UserConnection]) -> Vec<PublicSite> {
    let mut used: HashSet<_> = connections
        .iter()
        .filter(|c| c.is_visible)
        .filter_map(|c| c.metadata.as_ref()?.get("profile_url")?.as_str())
        .filter_map(|raw| usable_link("website", raw))
        .map(|url| identity(&url))
        .collect();
    sites
        .into_iter()
        .filter(|site| used.insert(identity(&site.url)))
        .collect()
}

impl PublicSite {
    fn labels(&self) -> (String, String) {
        let domain = host(&self.url);
        let path = self.url.path().trim_matches('/');
        let account = path.trim_start_matches('@');
        let name = provider_label(self.provider);
        if matches!(PROVIDERS[self.provider], "instagram" | "x" | "tiktok")
            && !account.is_empty()
            && account
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        {
            return (format!("@{account}"), name.to_owned());
        }
        let destination = if path.is_empty() {
            domain.to_owned()
        } else {
            format!("{domain}/{path}")
        };
        if PROVIDERS[self.provider] == "website" {
            (
                domain.to_owned(),
                if path.is_empty() {
                    name.to_owned()
                } else {
                    format!("/{path}")
                },
            )
        } else {
            (name.to_owned(), destination)
        }
    }
}

fn site_image(
    images: &mut crate::media::Images,
    host: &str,
    cx: &mut gpui::App,
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let source = favicon_source(host)?;
    images.get_fit_playing(&source, 18, false, cx)
}

pub(super) fn profile_site_icon(
    images: &mut crate::media::Images,
    id: String,
    host: &str,
    tint: gpui::Rgba,
    cx: &mut gpui::App,
) -> AnyElement {
    if !cfg!(test) && crate::bench::requested().is_none() {
        if let Some(image) = site_image(images, host, cx) {
            return crate::media::picture(image, id)
                .size(px(18.0))
                .rounded(px(2.0))
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element();
        }
    }
    crate::ui::icon("icons/solar-link-bold-duotone.svg", 18.0, tint).into_any_element()
}

impl HomeView {
    pub(crate) fn public_site_rows(
        &mut self,
        sites: Vec<PublicSite>,
        connections: &[UserConnection],
        dm_palette: Option<&Palette>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (surface, ink, muted, inset, hover) = match dm_palette {
            Some(p) => ("dm", p.soft_body(), p.muted(), p.inset, p.hover),
            None => (
                "pm",
                Theme::text_secondary(),
                Theme::text_muted(),
                Theme::surface_inset(),
                crate::theme::alpha(Theme::surface_overlay(), 0.5),
            ),
        };
        distinct_sites(sites, connections)
            .into_iter()
            .enumerate()
            .map(|(i, site)| {
                let (title, subtitle) = site.labels();
                let image = profile_site_icon(
                    &mut self.images,
                    format!("{surface}-link-icon-{i}"),
                    host(&site.url),
                    muted,
                    cx,
                );
                let id = format!("{surface}-profile-link-{i}");
                div()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .h(px(48.0))
                    .flex_none()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(inset)
                            .child(image),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .line_height(px(15.0))
                                    .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                                    .text_color(ink)
                                    .child(SharedString::from(title)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.0))
                                    .line_height(px(14.0))
                                    .text_color(muted)
                                    .child(SharedString::from(subtitle)),
                            ),
                    )
                    .when(site.verified, |row| {
                        row.child(crate::ui::icon(
                            "icons/solar-verified-check-bold.svg",
                            14.0,
                            Theme::status_success(),
                        ))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.confirm_external_url(site.url.to_string(), cx)))
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn profile_site_preview_reads_only_the_settled_host_from_the_image_cache(cx: &mut gpui::TestAppContext) {
        let mut preview = SitePreview::default();
        let now = Instant::now();
        assert!(preview.change(site_host("https://example.org/private?detail=hidden"), now));
        assert!(preview.ready(now + Duration::from_millis(499)).is_none());
        let host = preview.ready(now + SitePreview::DELAY).unwrap();
        let source = favicon_source(host).unwrap();
        assert_eq!(source, "https://www.google.com/s2/favicons?domain=example.org&sz=32");
        cx.update(|cx| {
            // Seed both cache outcomes before calling the native loader. No remote requests.
            let mut images = crate::media::Images;
            crate::media::seed_test_image(&source, Some((32, 32)), cx);
            assert!(site_image(&mut images, host, cx).is_some());
            crate::media::seed_test_image(&source, None, cx);
            assert!(site_image(&mut images, host, cx).is_none());
        });
    }

    #[test]
    fn profile_connections_show_handles_and_keep_only_distinct_public_links() {
        let card = Card::read(
            Instant::now(),
            json!({"joined":"2024-03-07","links":[
                {"provider":"instagram","url":"https://www.instagram.com/example.name/?igsh=abc","verified":true},
                {"provider":"website","url":"https://github.com/test/"},
                {"provider":"website","url":"https://www.github.com/test"},
                {"provider":"website","url":"https://example.org","verified":true},
                {"provider":"website","url":"https://private.example.org","visible":false},
                {"provider":"x","url":"javascript:bad"}
            ]}),
        )
        .unwrap();
        let oauth = UserConnection {
            is_visible: true,
            metadata: Some(HashMap::from([(
                "profile_url".to_owned(),
                json!("https://github.com/test"),
            )])),
            ..Default::default()
        };
        assert_eq!(distinct_sites(public_sites(&card), &[]).len(), 3);
        let sites = distinct_sites(public_sites(&card), &[oauth]);
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[0].labels(), ("@example.name".into(), "Instagram".into()));
        assert!(!sites[0].verified);
        assert!(sites[1].verified);
    }
}
