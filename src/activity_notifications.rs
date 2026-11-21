use crate::action_button::ActionButtonProps;
use crate::{
    activity::{Channel, Content, Record, Timing},
    state::{Pane, Workbench},
};
use plot::PlotGeometry;
use std::collections::{BTreeMap, BTreeSet};
use zgui::prelude::*;
use zgui_ui::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct Notice {
    id: usize,
    ids: Vec<usize>,
    x: f64,
    left: f64,
    row: usize,
    text: String,
    help: String,
}
fn notices(
    records: &[Record],
    range: plot::Range,
    geometry: PlotGeometry,
    width: f64,
    channels: &BTreeSet<Channel>,
    names: &BTreeMap<String, String>,
) -> Vec<Notice> {
    let mut groups = BTreeMap::<i64, Vec<&Record>>::new();
    for record in records.iter().filter(|r| {
        channels.contains(&r.channel) && (r.channel != Channel::Settings || r.is_change())
    }) {
        let Some(t) = record.timing.seconds() else {
            continue;
        };
        if t < range.min || t > range.max {
            continue;
        }
        let x = geometry.x(t, range);
        groups
            .entry((x / 150.).floor() as i64)
            .or_default()
            .push(record);
    }
    groups
        .into_values()
        .take(256)
        .enumerate()
        .map(|(index, records)| {
            let first = records[0];
            let t = first.timing.seconds().unwrap();
            let estimated = records
                .iter()
                .any(|r| matches!(r.timing, Timing::RecordPosition(_)));
            let text = if records.len() > 1 {
                format!(
                    "{} {}",
                    records.len(),
                    if records.iter().all(|r| r.is_change()) {
                        "setting changes"
                    } else {
                        "records"
                    }
                )
            } else if let Content::Parameter { name, value, .. } = &first.content {
                format!("{name} → {value}")
            } else {
                let full = first.display_text(names);
                full.lines().next().unwrap_or_default().to_owned()
            };
            let mut help = records
                .iter()
                .take(4)
                .map(|r| {
                    format!(
                        "{} · {}\n{}",
                        r.timing.label(),
                        r.timing.description(),
                        r.display_text(names)
                    )
                })
                .collect::<Vec<_>>();
            if records.len() > help.len() {
                help.push(format!(
                    "{} more · Open marker to view all",
                    records.len() - help.len()
                ));
            }
            Notice {
                id: first.id,
                ids: records.iter().map(|r| r.id).collect(),
                x: geometry.x(t, range),
                left: geometry.x(t, range).clamp(0., (width - 150.).max(0.)),
                row: index % 3,
                text: format!("{}{text}", if estimated { "≈ " } else { "" }),
                help: help.join("\n\n"),
            }
        })
        .collect()
}
#[component]
pub fn ActivityNotifications(
    workbench: Workbench,
    pane: Pane,
    visible: Signal<bool, LocalStorage>,
) -> impl IntoView {
    install_stylesheet("enlumi-activity", include_str!("activity.css"));
    let fit = zgui::reactive::RenderEffect::new(move |_| {
        if pane.activity_annotations.with(BTreeSet::is_empty)
            || !pane.plot.auto_fit.get()
            || !pane.lines.with(Vec::is_empty)
            || pane.analysis.with(Option::is_some)
            || pane.trajectory.with(Option::is_some)
            || workbench.loading.get()
        {
            return;
        }
        let duration = workbench
            .log
            .with(|l| l.as_ref().map_or(0., |l| l.duration));
        if duration > 0. {
            let y = pane.plot.ranges.get_untracked().y;
            pane.plot.auto_fit.set(false);
            let _ = pane
                .plot
                .set_view(plot::Ranges::new((0., duration), (y.min, y.max)));
        }
    });
    on_cleanup_local(move || drop(fit));
    let host = NodeRef::new();
    let bounds = host.observe_border_box();
    let labels = Memo::new(move |_| {
        let channels = pane.activity_annotations.get();
        if !visible.get() || channels.is_empty() {
            return Vec::new();
        }
        let Some(bounds) = bounds.get() else {
            return Vec::new();
        };
        let width = f64::from(bounds.size.width.0 / host.scale());
        let height = f64::from(bounds.size.height.0 / host.scale());
        let Some(g) = PlotGeometry::with_bounds(0., 0., width, height, width, height) else {
            return Vec::new();
        };
        let range = pane.plot.ranges.get().x;
        workbench.log.with(|l| {
            l.as_ref().map_or_else(Vec::new, |l| {
                workbench
                    .activity
                    .event_names
                    .with(|names| notices(&l.activity, range, g, width, &channels, names))
            })
        })
    });
    plot::zgui_svg::register_description(
        plot::zgui_svg::SnapshotLayer::Foreground,
        move |description| {
            for notice in labels.get_untracked() {
                let style = plot::zgui_plot::theme::legend_box();
                let text_style = plot::zgui_plot::theme::tick_text();
                description.rects.push(plot::SvgRect {
                    x: notice.x,
                    y: 4. + notice.row as f64 * 26.,
                    width: 1.,
                    height: 6.,
                    fill: text_style.color.clone(),
                    opacity: 1.,
                    stroke: None,
                    stroke_opacity: 0.,
                    stroke_width: 0.,
                    radius: 0.,
                });
                let text = if notice.text.chars().count() > 22 {
                    format!("{}…", notice.text.chars().take(21).collect::<String>())
                } else {
                    notice.text
                };
                description.rects.push(plot::SvgRect {
                    x: notice.left,
                    y: 10. + notice.row as f64 * 26.,
                    width: (text.chars().count() as f64 * 6.2 + 12.).min(150.),
                    height: 23.,
                    fill: style.fill,
                    opacity: style.fill_opacity,
                    stroke: style.stroke,
                    stroke_opacity: style.stroke_opacity,
                    stroke_width: 1.,
                    radius: 0.,
                });
                description.text.push(plot::SvgText {
                    x: notice.left + 6.,
                    y: 25. + notice.row as f64 * 26.,
                    text,
                    color: text_style.color,
                    opacity: 1.,
                    font_size: 11.,
                    font_weight: 400,
                    anchor: plot::TextAnchor::Start,
                    stroke: None,
                    stroke_width: 0.,
                });
            }
        },
    );
    view! {column(class="activity-notification-layer",node_ref=host) {
        for id in move ||labels.with(|items|items.iter().map(|item|item.id).collect::<Vec<_>>()),key=|id|*id {
            ActivityMarker(workbench=workbench,notice=Memo::new(move |_|labels.with(|items|items.iter().find(|item|item.id==id).cloned())))
        }
    }}
}

#[component]
fn ActivityMarker(workbench: Workbench, notice: Memo<Option<Notice>>) -> impl IntoView {
    view! {Tooltip {
        TooltipTrigger(class="activity-marker",
            style:left=move ||notice.get().map(|item|format!("{}px",item.left)),
            style:top=move ||notice.get().map(|item|format!("{}px",10+item.row*26))) {
            box(class="activity-marker-point",a11y:hidden=true,style:left=move ||notice.get().map(|item|format!("{}px",item.x-item.left)))
            ActionButton(class="activity-notification",a11y:label=move ||notice.get().map_or_else(String::new,|item|item.text),
                on:pointer_down=move |e|e.stop_propagation(),
                on:click=move |e|{if let Some(item)=notice.get_untracked(){workbench.select_activity_group(item.ids);}e.stop_propagation();}) {
                text {{move ||notice.get().map_or_else(String::new,|item|item.text)}}
            }
        }
        TooltipContent(class="activity-marker-tooltip") {
            text(class="activity-marker-tooltip-text") {{move ||notice.get().map_or_else(String::new,|item|item.help)}}
        }
    }}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_notification_clusters_keep_ids_and_ignore_untimed_or_offscreen_records() {
        use crate::activity::{Builder, Phase, Value};
        let mut b = Builder::default();
        for (i, t) in [
            Timing::Exact(1.),
            Timing::RecordPosition(1.01),
            Timing::Unknown,
            Timing::Exact(8.),
        ]
        .into_iter()
        .enumerate()
        {
            b.parameter(
                1,
                i,
                t,
                "test".into(),
                format!("GAIN{i}"),
                Value::Integer(1),
                Phase::Change,
                String::new(),
            );
        }
        let g = PlotGeometry::with_bounds(0., 0., 600., 300., 600., 300.).unwrap();
        let labels = notices(
            &b.records,
            plot::Range { min: 0., max: 5. },
            g,
            600.,
            &BTreeSet::from([Channel::Settings]),
            &BTreeMap::new(),
        );
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].ids, vec![0, 1]);
        assert!(labels[0].text.contains("2 setting changes"));
        assert!(labels[0].help.contains("actual change time unknown"));
        assert!(labels[0].left >= 0. && labels[0].left < 600.);
    }
}
