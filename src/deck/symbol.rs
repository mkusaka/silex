//! Row marks are drawn in points, independent of installed symbol fonts.
use super::{Kind, egui, link_preview};
use egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Mark {
    Code,
    Note,
    Picture,
    Color,
    Web,
    Video,
    Issue,
    Pin,
}

pub(super) fn identify(kind: Kind, link: Option<link_preview::Kind>) -> (Mark, &'static str) {
    use link_preview::Kind as Link;
    match (kind, link) {
        (Kind::Link, Some(Link::Pull)) => (Mark::Code, "PR"),
        (Kind::Link, Some(Link::Commit)) => (Mark::Code, "Commit"),
        (Kind::Link, Some(Link::Post)) => (Mark::Note, "Post"),
        (Kind::Link, Some(Link::Video)) => (Mark::Video, "Video"),
        (Kind::Link, Some(Link::Issue)) => (Mark::Issue, "Issue"),
        (Kind::Link, _) => (Mark::Web, ""),
        (Kind::Text, _) => (Mark::Note, ""),
        (Kind::Image, _) => (Mark::Picture, ""),
        (Kind::Code, _) => (Mark::Code, ""),
        (Kind::Color, _) => (Mark::Color, ""),
    }
}

pub(super) fn paint(p: &Painter, center: Pos2, mark: Mark, selected: bool) {
    let ink = if selected {
        Color32::WHITE
    } else {
        Color32::from_gray(215)
    };
    let edge = Stroke::new(1.35_f32, ink);
    let point = |x, y| center + vec2(x, y);
    let line = |x, y, u, v| {
        p.line_segment([point(x, y), point(u, v)], edge);
    };
    let fill = |vertices| {
        p.add(Shape::convex_polygon(vertices, ink, Stroke::NONE));
    };
    match mark {
        Mark::Code => {
            for sign in [-1., 1.] {
                line(3. * sign, -3., 6. * sign, 0.);
                line(3. * sign, 3., 6. * sign, 0.);
            }
            line(-1., 4., 1., -4.);
        }
        Mark::Web => {
            p.circle_stroke(center, 5.4, edge);
            line(-5., 0., 5., 0.);
            p.add(Shape::ellipse_stroke(
                center,
                vec2(2.4, 5.4),
                Stroke::new(1_f32, ink),
            ));
        }
        Mark::Note => {
            line(-4.5, -3., 4.5, -3.);
            line(-4.5, 0., 4.5, 0.);
            line(-4.5, 3., 1.5, 3.);
        }
        Mark::Pin => {
            line(-4., 4., 1., -1.);
            line(2., -5., 5., -2.);
            fill(vec![
                point(-4., -1.),
                point(0., -2.),
                point(2., 0.),
                point(1., 4.),
            ]);
            fill(vec![
                point(-0.5, -1.5),
                point(2.5, -4.5),
                point(4.5, -2.5),
                point(1.5, 0.5),
            ]);
        }
        Mark::Video => fill(vec![point(-3., -4.5), point(4., 0.), point(-3., 4.5)]),
        Mark::Picture => {
            p.rect_stroke(
                egui::Rect::from_center_size(center, vec2(11., 9.)),
                1.,
                edge,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(point(-2., -1.5), 1., ink);
            line(-3., 4., 2., -1.);
            line(2., -1., 5., 2.);
        }
        Mark::Issue => {
            p.circle_stroke(center, 5., edge);
            p.circle_filled(center, 1.4, ink);
        }
        Mark::Color => {
            for sign in [-1., 1.] {
                line(-4., 2. * sign, 4., 2. * sign);
                line(2. * sign - 1., 4., 2. * sign + 1., -4.);
            }
        }
    }
}

#[test]
fn rich_links_use_distinct_marks_without_reclassifying_other_clips() {
    use link_preview::Kind as Link;
    assert_eq!(identify(Kind::Link, None), (Mark::Web, ""));
    for (kind, mark, label) in [
        (Link::Pull, Mark::Code, "PR"),
        (Link::Post, Mark::Note, "Post"),
        (Link::Video, Mark::Video, "Video"),
        (Link::Issue, Mark::Issue, "Issue"),
        (Link::Commit, Mark::Code, "Commit"),
    ] {
        assert_eq!(identify(Kind::Link, Some(kind)), (mark, label));
        assert_eq!(identify(Kind::Text, Some(kind)), (Mark::Note, ""));
    }
}
