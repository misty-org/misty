use misty_office::docs::layout::paginate::PageConfig;
use misty_office::docs::layout::units::Size;
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::SectionId;

fn config(header_height: Twip, footer_height: Twip) -> PageConfig {
    PageConfig {
        section: SectionId::new(NodeId::from_parts(9, 1).unwrap()),
        page_size: Size::new(Twip(11_906), Twip(16_838)),
        margin_top: Twip(567),
        margin_bottom: Twip(278),
        margin_start: Twip(709),
        margin_end: Twip(709),
        header_distance: Twip(737),
        footer_distance: Twip(737),
        header_height,
        footer_height,
    }
}

fn body_top(config: &PageConfig) -> Twip {
    config.content_area().origin.y
}

fn body_bottom(config: &PageConfig) -> Twip {
    let area = config.content_area();
    area.origin.y + area.size.height
}

#[test]
fn a_section_with_no_header_starts_the_body_at_the_top_margin() {
    let config = config(Twip::ZERO, Twip::ZERO);
    assert_eq!(
        body_top(&config),
        Twip(567),
        "no header part exists, so `w:pgMar/@w:header` must not move the body"
    );
}

#[test]
fn a_section_with_no_footer_ends_the_body_at_the_bottom_margin() {
    let config = config(Twip::ZERO, Twip::ZERO);
    assert_eq!(
        body_bottom(&config),
        Twip(16_838 - 278),
        "no footer part exists, so `w:pgMar/@w:footer` must not move the body"
    );
}

#[test]
fn a_band_that_reaches_past_its_margin_still_moves_the_body() {
    let config = config(Twip(200), Twip(300));
    assert_eq!(
        body_top(&config),
        Twip(937),
        "a real header band below the top margin must push the body down"
    );
    assert_eq!(
        body_bottom(&config),
        Twip(16_838 - 1_037),
        "a real footer band above the bottom margin must pull the body up"
    );
}

#[test]
fn a_band_that_fits_inside_its_margin_costs_the_body_nothing() {
    let mut config = config(Twip(100), Twip(100));
    config.margin_top = Twip(1_000);
    config.margin_bottom = Twip(1_000);
    assert_eq!(body_top(&config), Twip(1_000));
    assert_eq!(body_bottom(&config), Twip(16_838 - 1_000));
}
