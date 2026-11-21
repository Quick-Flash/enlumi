use crate::{
    action_button::ActionButtonProps,
    activity::Channel,
    state::{Pane, Workbench},
};
use zgui::prelude::*;

impl Workbench {
    pub fn attach_activity(self, pane: Pane, channel: Channel) -> bool {
        if pane.analysis.with_untracked(Option::is_some)
            || pane.trajectory.with_untracked(Option::is_some)
        {
            return false;
        }
        pane.activity_annotations.update(|channels| {
            channels.insert(channel);
        });
        if pane.lines.with_untracked(Vec::is_empty) {
            let duration = self
                .log
                .with_untracked(|l| l.as_ref().map_or(0., |l| l.duration));
            if duration > 0. {
                let ranges = pane.plot.ranges.get_untracked();
                pane.plot.auto_fit.set(false);
                let _ = pane.plot.set_view(plot::Ranges::new(
                    (0., duration),
                    (ranges.y.min, ranges.y.max),
                ));
            }
        }
        true
    }
    pub fn move_activity_annotation(
        self,
        position: zgui::geom::Point<zgui::geom::CssPx, zgui::geom::Css>,
    ) {
        let ui = self.activity;
        let Some((channel, start, moving)) = ui.drag.get_untracked() else {
            return;
        };
        let point = kurbo::Point::new(f64::from(position.x.0), f64::from(position.y.0));
        let moving = moving || start.distance(point) >= 4.;
        ui.drag.set(Some((channel, start, moving)));
        ui.target.set(
            moving
                .then(|| self.hit_plot(position.x.0, position.y.0))
                .flatten()
                .filter(|id| {
                    self.find(*id).is_some_and(|p| {
                        p.trajectory.with_untracked(Option::is_none)
                            && p.analysis.with_untracked(Option::is_none)
                    })
                }),
        );
    }
    pub fn cancel_activity_annotation(self) {
        self.activity.drag.set(None);
        self.activity.target.set(None);
    }
}
#[component]
pub fn ActivityAnnotationSource(workbench: Workbench) -> impl IntoView {
    let ui = workbench.activity;
    let attach = move |pane, channel| {
        if workbench.attach_activity(pane, channel) {
            workbench.filters_open.set(false);
        } else {
            workbench
                .status
                .set("Choose a time plot for activity markers".into());
        }
    };
    view! {
        control(class="app-action activity-annotation-source",tabindex=Focus::Sequential,a11y:role=Role::Button,
            a11y:label=move ||format!("Plot {}: click to add to active time plot or drag onto a time plot",ui.channel.get().annotation()),
            on:pointer_down=move |e|{if e.button==Some(zgui::vocab::PointerButton::Primary){workbench.filters_open.set(false);ui.drag.set(Some((ui.channel.get_untracked(),kurbo::Point::new(f64::from(e.position.x.0),f64::from(e.position.y.0)),false)));e.capture_pointer();}},
            on:pointer_move=move |e|workbench.move_activity_annotation(e.position),
            on:pointer_up=move |e|{
                if let Some((channel,_,moving))=ui.drag.get_untracked(){
                    let pane=if moving{ui.target.get_untracked().and_then(|id|workbench.find(id))}else{Some(workbench.pane())};
                    if let Some(pane)=pane{attach(pane,channel);}
                }
                workbench.cancel_activity_annotation();e.release_pointer();
            },
            on:pointer_cancel=move |e|{workbench.cancel_activity_annotation();e.release_pointer();},
            on:key_down=move |e|{if matches!(e.key,zgui::vocab::Key::Named(zgui::vocab::NamedKey::Enter|zgui::vocab::NamedKey::Space)){attach(workbench.pane(),ui.channel.get_untracked());e.prevent_default();}}
        ) {text {"Add to plot"}}
    }
}
#[component]
pub fn ActivityAnnotationLegend(pane: Pane) -> impl IntoView {
    view! {for channel in move ||pane.activity_annotations.get(),key=|channel|*channel {
        row(class="activity-notification-legend") {text {{channel.annotation()}}
            ActionButton(icon=true,a11y:label=format!("Remove {} from this plot",channel.annotation()),on:click=move |_|pane.activity_annotations.update(|channels|{channels.remove(&channel);})) {"×"}
        }
    }}
}
