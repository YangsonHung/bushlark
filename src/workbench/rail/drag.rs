use gpui_kit::{component::h_flex, prelude::FluentBuilder, *};

use super::{BUTTON, Slot, Target, Tool, ToolRail, Workbench};
use crate::{
    settings::language,
    ui::{icon, theme::palette},
};

#[derive(Clone, Default)]
pub(super) struct DockBounds {
    pub(super) buttons: [Option<Bounds<Pixels>>; 4],
    pub(super) gaps: [Bounds<Pixels>; 3],
    panels: [Option<Bounds<Pixels>>; 3],
    content: Bounds<Pixels>,
    placeholder: Option<Slot>,
}

impl ToolRail {
    pub(in crate::workbench) fn panel_bounds(
        &self,
        tool: Tool,
    ) -> impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + use<> {
        let slot = self.slot(tool);
        let bounds = self.bounds.clone();
        move |rect, _, _| bounds.borrow_mut().panels[slot as usize] = Some(rect)
    }

    pub(in crate::workbench) fn content_bounds(
        &self,
    ) -> impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + use<> {
        let bounds = self.bounds.clone();
        move |rect, _, _| bounds.borrow_mut().content = rect
    }
}

impl DockBounds {
    pub(super) fn reset(&mut self, placeholder: Option<Slot>) {
        *self = Self {
            placeholder,
            ..Self::default()
        };
    }

    // The preview and the eventual mouse release resolve the same hit areas.
    fn target(&self, rail: &ToolRail, cursor: Point<Pixels>) -> Option<Target> {
        for &tool in rail.layout.groups.iter().flatten() {
            if self.buttons[tool as usize].is_some_and(|rect| rect.contains(&cursor)) {
                return Some(Target::Swap(tool));
            }
        }

        let divider = self.gaps[Slot::Top as usize];
        if (divider.left()..divider.right()).contains(&cursor.x)
            && (self.content.top()..self.content.bottom()).contains(&cursor.y)
        {
            let slot = if cursor.y < divider.bottom() {
                Slot::Top
            } else if cursor.y < self.gaps[Slot::Bottom as usize].top() {
                Slot::Lower
            } else {
                Slot::Bottom
            };
            return Some(Target::Group(slot));
        }
        self.panel_at(cursor).map(Target::Group)
    }

    fn panel_at(&self, cursor: Point<Pixels>) -> Option<Slot> {
        if !self.content.contains(&cursor) {
            return None;
        }
        let [upper, lower, bottom] = self.panels;
        if bottom.is_some_and(|b| b.contains(&cursor))
            || self.content.bottom() - cursor.y <= px(40.)
        {
            return Some(Slot::Bottom);
        }
        let side = upper.or(lower);
        let right = side.map_or(self.content.left() + px(40.), |b| b.right());
        if cursor.x > right {
            return None;
        }
        let split = match (upper, lower) {
            (Some(top), Some(bottom)) => (top.bottom() + bottom.top()) / 2.,
            _ => side.unwrap_or(self.content).center().y,
        };
        Some(if cursor.y < split {
            Slot::Top
        } else {
            Slot::Lower
        })
    }

    fn panel(
        &self,
        workbench: &Workbench,
        next: &ToolRail,
        slot: Slot,
        w: &Window,
    ) -> Bounds<Pixels> {
        let rail = &workbench.rail;
        let sides = next.side_tools(w);
        let bottom = next.active(Slot::Bottom);
        let same_bottom = rail.active(Slot::Bottom) == bottom;
        if let Some(bounds) = self.panels[slot as usize]
            && same_bottom
            && (slot == Slot::Bottom || sides == rail.side_tools(w))
        {
            return bounds;
        }

        let mut area = self.content;
        if let Some(tool) = bottom {
            let height = match self.panels[Slot::Bottom as usize] {
                Some(rect) if same_bottom => rect.size.height,
                _ => tool.bottom_height(w),
            };
            let height = height.min(area.size.height - next.min_top_height(w));
            if slot == Slot::Bottom {
                area.origin.y = area.bottom() - height;
                area.size.height = height;
                return area;
            }
            area.size.height -= height + px(5.);
        }
        area.size.width = self.panels[Slot::Top as usize]
            .or(self.panels[Slot::Lower as usize])
            .map_or_else(|| workbench.side_width(w) - px(5.), |rect| rect.size.width);
        if let [Some(upper), Some(lower)] = sides {
            let (height, _) = next.side_split(w, upper, lower);
            let height = height
                .max(lower.min_side_height())
                .min(area.size.height - upper.min_side_height());
            if slot == Slot::Lower {
                area.origin.y = area.bottom() - height;
                area.size.height = height;
            } else {
                area.size.height -= height + px(5.);
            }
        }
        area
    }
}

#[derive(Clone)]
pub(in crate::workbench) struct DraggedTool {
    pub(super) owner: WeakEntity<Workbench>,
    pub(super) tool: Tool,
}

pub(super) struct Preview {
    pub(super) drag: DraggedTool,
    initial: DockBounds,
    window: WindowId,
    _cancel: Subscription,
}

impl DraggedTool {
    pub(super) fn start(&self, _: Point<Pixels>, w: &mut Window, cx: &mut App) -> Entity<Preview> {
        let window = w.window_handle().window_id();
        let cancel = crate::ui::cancel_drag_on_escape(window, cx);
        self.owner
            .update(cx, |workbench, cx| {
                let preview = cx.new(|_| Preview {
                    drag: self.clone(),
                    initial: workbench.rail.bounds.borrow().clone(),
                    window,
                    _cancel: cancel,
                });
                workbench.rail.preview = preview.downgrade();
                cx.notify();
                preview
            })
            .unwrap()
    }
}

impl Preview {
    // Keep the original hit areas stable while icons shift, but let the user
    // release on the visible placeholder or return to it through its group.
    pub(super) fn placement(&self, rail: &ToolRail, w: &Window) -> Option<(Target, ToolRail)> {
        let cursor = w.mouse_position();
        let visible = rail.bounds.borrow();
        let target = visible
            .placeholder
            .and_then(|slot| {
                let hit = visible.target(rail, cursor)?;
                (hit == Target::Swap(self.drag.tool) || hit == Target::Group(slot))
                    .then_some(Target::Group(slot))
            })
            .or_else(|| self.initial.target(rail, cursor))?;
        let mut next = rail.clone();
        next.place(self.drag.tool, target);
        Some((target, next))
    }
}

impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self
            .drag
            .owner
            .upgrade()
            .filter(|_| w.window_handle().window_id() == self.window)
        else {
            return div();
        };
        let p = palette(cx);
        let tr = language(cx);
        let workbench = owner.read(cx);
        let rail = &workbench.rail;
        let bounds = rail.bounds.borrow();
        let tool = self.drag.tool;
        let cursor = w.mouse_position();
        let placement = self.placement(rail, w);
        let ghost = Bounds::centered_at(cursor, size(px(BUTTON), px(BUTTON)));
        let tint = p
            .menu_selection()
            .opacity(if p.light { 0.55 } else { 0.50 });
        let background = if p.light {
            p.paper
        } else {
            p.surface.blend(p.ink.opacity(0.24))
        };
        div()
            .when_some(placement, |layer, (target, mut next)| {
                next.show(tool);
                let slot = next.slot(tool);
                let marker_tool = match target {
                    Target::Swap(other) => other,
                    Target::Group(_) => tool,
                };
                let marker = bounds.buttons[marker_tool as usize].unwrap().origin;
                let hint = match target {
                    Target::Swap(other) if other != tool => {
                        tr("Swap with {tool}", "与{tool}交换位置").replace("{tool}", other.name(tr))
                    }
                    _ => slot.move_label(tr).to_owned(),
                };
                // For a swap, identify the whole panel being exchanged, even
                // when the two tools have different preferred heights.
                let panel = match (target, bounds.panels[slot as usize]) {
                    (Target::Swap(_), Some(panel)) => panel,
                    _ => bounds.panel(workbench, &next, slot, w),
                }
                .inset(px(-2.));
                layer
                    .child(
                        anchored().position(panel.origin).child(
                            div()
                                .id("dock-preview")
                                .test_support()
                                .w(panel.size.width)
                                .h(panel.size.height)
                                .bg(tint),
                        ),
                    )
                    .child(
                        anchored().position(marker).child(
                            div()
                                .id("dock-marker")
                                .test_support()
                                .size(px(BUTTON))
                                .bg(tint)
                                .border_1()
                                .border_dashed()
                                .border_color(p.focus),
                        ),
                    )
                    .child(
                        anchored()
                            .attach(ghost, Anchor::TopRight)
                            .offset(point(px(10.), px(-2.)))
                            .child(
                                h_flex()
                                    .id("dock-hint")
                                    .test_support()
                                    .aria_label(hint.clone())
                                    .h(px(34.))
                                    .px(px(12.))
                                    .whitespace_nowrap()
                                    .text_size(px(13.))
                                    .text_color(p.ink)
                                    .bg(background)
                                    .border_1()
                                    .border_color(p.input_border)
                                    .rounded(px(4.))
                                    .shadow_md()
                                    .child(hint),
                            ),
                    )
            })
            .child(
                anchored().position(ghost.origin).child(
                    h_flex()
                        .id("dock-drag")
                        .test_support()
                        .size(px(BUTTON))
                        .justify_center()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(p.input_border)
                        .bg(background.opacity(0.91))
                        .shadow_md()
                        .child(icon(tool.glyph()).size(px(21.)).text_color(p.ink)),
                ),
            )
    }
}

impl Workbench {
    pub(in crate::workbench) fn drop_tool(
        &mut self,
        drag: &DraggedTool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if drag.owner != cx.entity() {
            return;
        }
        let Some(preview) = self.rail.preview.upgrade() else {
            return;
        };
        let Some((target, next)) = preview.read(cx).placement(&self.rail, w) else {
            return;
        };
        if matches!(target, Target::Swap(other) if other == drag.tool) {
            return;
        }
        self.rail = next;
        self.save_rail(w, cx);
    }
}
