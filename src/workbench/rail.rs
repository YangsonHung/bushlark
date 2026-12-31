mod drag;

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        ElementExt, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::{ContextMenuExt, DropdownMenu},
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use serde::{Deserialize, Serialize};

use super::{Panel, Workbench};
use crate::settings::{Settings, Translate, language};
use crate::shortcuts::{BrowseFiles, ShowChanges, ShowTerminal, hint};
use crate::ui::{icon, menu_item, theme::palette};
use drag::{DockBounds, DraggedTool, Preview};

const BUTTON: f32 = 30.;
const BUTTON_GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tool {
    Commit,
    Project,
    Terminal,
    Git,
}

impl Tool {
    pub(super) fn min_side_height(self) -> Pixels {
        px(if self == Tool::Commit { 255. } else { 98. })
    }

    pub(super) fn min_bottom_height(self) -> Pixels {
        px(if self == Tool::Commit { 252. } else { 118. })
    }

    pub(super) fn bottom_height(self, w: &Window) -> Pixels {
        ((w.viewport_size().height - px(70.)) * 0.35).max(self.min_bottom_height())
    }

    fn name(self, tr: Translate) -> &'static str {
        match self {
            Self::Commit => tr("Commit", "提交"),
            Self::Project => tr("Project", "项目"),
            Self::Terminal => tr("Terminal", "终端"),
            Self::Git => "Git",
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Commit => Glyph::GitCommitHorizontal,
            Self::Project => Glyph::Folder,
            Self::Terminal => Glyph::SquareTerminal,
            Self::Git => Glyph::GitBranch,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Top,
    Lower,
    Bottom,
}

impl Slot {
    pub(super) const ALL: [Self; 3] = [Self::Top, Self::Lower, Self::Bottom];

    pub(super) fn move_label(self, tr: Translate) -> &'static str {
        match self {
            Self::Top => tr("Move to Left Top", "移到左上方"),
            Self::Lower => tr("Move to Left Bottom", "移到左下方"),
            Self::Bottom => tr("Move to Bottom", "移到底部"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RailLayout {
    groups: [Vec<Tool>; 3],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    project_removed: bool,
}

impl Default for RailLayout {
    fn default() -> Self {
        Self {
            project_removed: false,
            groups: [
                vec![Tool::Commit],
                vec![Tool::Project],
                vec![Tool::Terminal, Tool::Git],
            ],
        }
    }
}

#[derive(Clone)]
pub(super) struct ToolRail {
    layout: RailLayout,
    bounds: Rc<RefCell<DockBounds>>,
    preview: WeakEntity<Preview>,
    active: [Option<Tool>; 3],
    sidebar_hidden: bool,
    pub(super) focused: Option<Tool>,
    last_side: Slot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Swap(Tool),
    Group(Slot),
}

impl ToolRail {
    pub(super) fn new(mut layout: RailLayout) -> Self {
        let tools = [Tool::Commit, Tool::Project, Tool::Terminal, Tool::Git];
        let saved = layout.groups.iter().flatten().copied().collect::<Vec<_>>();
        if saved.len() != tools.len() || tools.iter().any(|tool| !saved.contains(tool)) {
            layout = RailLayout::default();
        }
        let mut rail = Self {
            layout,
            bounds: Rc::default(),
            preview: WeakEntity::new_invalid(),
            active: [None; 3],
            sidebar_hidden: false,
            focused: None,
            last_side: Slot::Top,
        };
        rail.open_side_panels();
        rail.focused = rail.active(Slot::Top).or(rail.active(Slot::Lower));
        rail
    }

    pub(super) fn side_tools(&self, w: &Window) -> [Option<Tool>; 2] {
        let top = self.active(Slot::Top);
        let lower = self.active(Slot::Lower);
        if w.viewport_size().height < px(640.)
            && self.active(Slot::Bottom).is_some()
            && top.is_some()
            && lower.is_some()
        {
            return [self.active(self.last_side), None];
        }
        [top, lower]
    }

    pub(super) fn min_top_height(&self, w: &Window) -> Pixels {
        self.side_tools(w)
            .into_iter()
            .flatten()
            .map(Tool::min_side_height)
            .sum::<Pixels>()
            .max(px(148.))
            + px(5.)
    }

    pub(super) fn side_split(&self, w: &Window, upper: Tool, lower: Tool) -> (Pixels, bool) {
        let height = w.viewport_size().height - px(70.);
        let available = if self.active(Slot::Bottom).is_some() {
            height * 0.65
        } else {
            height
        };
        let larger = (available * 0.5).max(px(410.)).min(available * 0.69);
        let lower_height = if lower == Tool::Commit {
            larger
        } else if upper == Tool::Commit {
            available - larger
        } else {
            available / 2.
        };
        (lower_height, available < px(820.))
    }

    fn tools(&self, slot: Slot) -> impl Iterator<Item = Tool> {
        self.layout.groups[slot as usize]
            .iter()
            .copied()
            .filter(|&tool| tool != Tool::Project || !self.layout.project_removed)
    }

    fn open_side_panels(&mut self) {
        for slot in [Slot::Top, Slot::Lower] {
            if self.active(slot).is_some() {
                continue;
            }
            let tool = self
                .tools(slot)
                .find(|&tool| matches!(tool, Tool::Commit | Tool::Project));
            self.active[slot as usize] = tool;
        }
    }

    pub(super) fn slot(&self, tool: Tool) -> Slot {
        Slot::ALL
            .into_iter()
            .find(|&slot| self.layout.groups[slot as usize].contains(&tool))
            .unwrap()
    }

    pub(super) fn active(&self, slot: Slot) -> Option<Tool> {
        if self.sidebar_hidden && slot != Slot::Bottom {
            return None;
        }
        self.active[slot as usize]
    }

    pub(super) fn is_open(&self, tool: Tool) -> bool {
        self.active(self.slot(tool)) == Some(tool)
    }

    pub(super) fn show(&mut self, tool: Tool) {
        let slot = self.slot(tool);
        self.active[slot as usize] = Some(tool);
        self.focused = Some(tool);
        if slot != Slot::Bottom {
            self.sidebar_hidden = false;
            self.last_side = slot;
        }
    }

    pub(super) fn hide(&mut self, tool: Tool) {
        let slot = self.slot(tool);
        if self.active(slot) == Some(tool) {
            self.active[slot as usize] = None;
            if self.focused == Some(tool) {
                self.focused = None;
            }
        }
    }

    fn place(&mut self, tool: Tool, target: Target) {
        let source = self.slot(tool);
        let was_open = self.is_open(tool);
        let mut split = false;
        let groups = &mut self.layout.groups;
        match target {
            Target::Swap(other) => {
                for item in groups.iter_mut().flatten() {
                    if *item == tool {
                        *item = other;
                    } else if *item == other {
                        *item = tool;
                    }
                }
            }
            Target::Group(slot) => {
                split = source != Slot::Bottom
                    && slot != Slot::Bottom
                    && groups[source as usize].len() > 1
                    && groups[slot as usize].is_empty();
                groups[source as usize].retain(|item| *item != tool);
                if slot == Slot::Bottom {
                    groups[slot as usize].insert(0, tool);
                } else {
                    groups[slot as usize].push(tool);
                }
            }
        }
        let open = std::mem::take(&mut self.active);
        for item in open.into_iter().flatten() {
            self.show(item);
        }
        if was_open {
            self.show(tool);
        }
        if split {
            self.open_side_panels();
        }
    }
}

impl Workbench {
    pub(super) fn toggle_sidebar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.rail.sidebar_hidden = self.has_side(w);
        if !self.rail.sidebar_hidden {
            if self.rail.active(Slot::Top).is_none() && self.rail.active(Slot::Lower).is_none() {
                self.rail.open_side_panels();
            }
            self.rail_changed(cx);
            if self.wide_document() {
                self.show_log(w, cx);
            }
        }
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn move_tool(
        &mut self,
        tool: Tool,
        slot: Slot,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rail.place(tool, Target::Group(slot));
        self.save_rail(w, cx);
    }

    pub(super) fn set_project_removed(
        &mut self,
        removed: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rail.layout.project_removed != removed {
            self.rail.layout.project_removed = removed;
            if removed {
                self.hide_tool(Tool::Project, w, cx);
            }
            self.save_rail(w, cx);
        }
    }

    fn save_rail(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let saved = &mut cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap()
            .project
            .rail;
        if *saved != self.rail.layout {
            saved.clone_from(&self.rail.layout);
            self.save_project(w, cx);
        }
        self.rail_changed(cx);
    }

    fn rail_button(&self, tool: Tool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let name = tool.name(tr);
        let (id, hint) = match tool {
            Tool::Commit => ("changes-panel", hint(name, &ShowChanges, cx)),
            Tool::Project => ("files-panel", hint(name, &BrowseFiles, cx)),
            Tool::Terminal => ("terminal", hint(name, &ShowTerminal, cx)),
            Tool::Git => ("console", name.to_owned()),
        };
        let active = self.tool_visible(tool, window);
        let primary = active && self.rail.focused == Some(tool);
        let mut button = Button::new(id)
            .when_else(
                primary,
                |el| el.primary(),
                |el| el.ghost().when(active, |el| el.bg(p.hover)),
            )
            .tooltip(hint.clone())
            .accessibility_label(hint)
            .toggled(active)
            .with_size(px(26.))
            .size(px(BUTTON))
            .rounded(px(6.))
            .icon(icon(tool.glyph()).text_color(if primary { p.primary_ink } else { p.muted }))
            .on_click(cx.listener(move |this, _, w, cx| this.toggle_tool(tool, w, cx)));
        button.interactivity().on_drag(
            DraggedTool {
                owner: cx.weak_entity(),
                tool,
            },
            DraggedTool::start,
        );
        let owner = cx.weak_entity();
        let current = self.rail.slot(tool);
        button
            .context_menu(move |mut menu, _, _| {
                for slot in Slot::ALL {
                    if slot != current {
                        menu = menu.item(menu_item(
                            &owner,
                            slot.move_label(tr),
                            move |this, w, cx| {
                                this.move_tool(tool, slot, w, cx);
                            },
                        ));
                    }
                }
                menu
            })
            .into_any_element()
    }

    fn more_tools(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let owner = cx.weak_entity();
        let project_removed = self.rail.layout.project_removed;
        Button::new("more-tools")
            .ghost()
            .tooltip(tr("More", "更多"))
            .accessibility_label(tr("More", "更多"))
            .with_size(px(26.))
            .size(px(BUTTON))
            .rounded(px(6.))
            .icon(icon(Glyph::Ellipsis).text_color(p.muted))
            .dropdown_menu(move |mut menu, _, _| {
                if project_removed {
                    menu = menu.item(
                        menu_item(&owner, tr("Project", "项目"), |this, w, cx| {
                            this.show_project(w, cx)
                        })
                        .icon(icon(Glyph::Folder)),
                    );
                }
                for (panel, glyph) in [
                    (Panel::Worktrees, Glyph::FolderGit2),
                    (Panel::Submodules, Glyph::GitBranch),
                    (Panel::Remotes, Glyph::Cloud),
                    (Panel::Shelves, Glyph::Layers),
                ] {
                    menu = menu.item(
                        menu_item(&owner, panel.name(tr), move |this, w, cx| {
                            this.open_panel(panel, w, cx)
                        })
                        .icon(icon(glyph)),
                    );
                }
                menu.separator()
                    .item(
                        menu_item(&owner, tr("Branches", "分支"), |this, w, cx| {
                            this.open_branches(w, cx)
                        })
                        .icon(icon(Glyph::GitBranch)),
                    )
                    .item(
                        menu_item(&owner, tr("Bookmarks", "书签"), |this, w, cx| {
                            this.show_bookmarks(w, cx)
                        })
                        .icon(icon(Glyph::Bookmark)),
                    )
                    .item(
                        menu_item(&owner, tr("Find…", "查找…"), |this, w, cx| {
                            this.quick_actions(w, cx)
                        })
                        .icon(icon(Glyph::Search)),
                    )
                    .separator()
                    .item(
                        menu_item(
                            &owner,
                            tr("Reset Tool Layout", "重置工具布局"),
                            |this, w, cx| {
                                let open = this.rail.active;
                                this.rail = ToolRail::new(RailLayout::default());
                                for tool in open.into_iter().flatten() {
                                    this.rail.show(tool);
                                }
                                this.save_rail(w, cx);
                            },
                        )
                        .icon(icon(Glyph::RotateCcw)),
                    )
            })
            .into_any_element()
    }

    pub(super) fn rail(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let preview = self.rail.preview.upgrade().filter(|_| cx.has_active_drag());
        let placement = preview
            .as_ref()
            .and_then(|preview| preview.read(cx).placement(&self.rail, window));
        let (layout, placeholder) = match &placement {
            Some((Target::Group(slot), next)) => (next, Some(*slot)),
            _ => (&self.rail, None),
        };
        let moving = preview.as_ref().map(|preview| preview.read(cx).drag.tool);
        self.rail.bounds.borrow_mut().reset(placeholder);
        let group = |slot: Slot| {
            v_flex()
                .gap(px(BUTTON_GAP))
                .items_center()
                .children(layout.tools(slot).map(|tool| {
                    let bounds = self.rail.bounds.clone();
                    div()
                        .size(px(BUTTON))
                        .flex_shrink_0()
                        .when(moving != Some(tool), |cell| {
                            cell.child(self.rail_button(tool, window, cx))
                        })
                        .on_prepaint(move |rect, _, _| {
                            bounds.borrow_mut().buttons[tool as usize] = Some(rect)
                        })
                }))
        };
        let gap = |slot: Slot| {
            let bounds = self.rail.bounds.clone();
            h_flex()
                .id(("rail-drop", slot as usize))
                .w_full()
                .justify_center()
                .on_prepaint(move |rect, _, _| bounds.borrow_mut().gaps[slot as usize] = rect)
        };
        v_flex()
            .items_center()
            .w(px(40.))
            .flex_shrink_0()
            .h_full()
            .pt(px(3.))
            .pb_1()
            .child(group(Slot::Top))
            .child(
                gap(Slot::Top)
                    .h(px(17.))
                    .child(div().h_px().w(px(24.)).bg(p.line))
                    .test_support(),
            )
            .child(group(Slot::Lower))
            .child(div().h(px(BUTTON_GAP)))
            .child(self.more_tools(cx))
            .child(gap(Slot::Lower).flex_1().test_support())
            .child(gap(Slot::Bottom).flex_1().test_support())
            .child(group(Slot::Bottom))
            .into_any_element()
    }
}
