use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Sizable,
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
use crate::settings::{Settings, Translate, language, save_settings};
use crate::ui::{icon, menu_item, theme::palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tool {
    Commit,
    Project,
    Terminal,
    Git,
}

impl Tool {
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
    const ALL: [Self; 3] = [Self::Top, Self::Lower, Self::Bottom];

    fn move_label(self, tr: Translate) -> &'static str {
        match self {
            Self::Top => tr("Move to Upper Left", "移到左上方"),
            Self::Lower => tr("Move to Lower Left", "移到左下方"),
            Self::Bottom => tr("Move to Bottom", "移到底部"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RailLayout {
    groups: [Vec<Tool>; 3],
}

impl Default for RailLayout {
    fn default() -> Self {
        Self {
            groups: [
                vec![Tool::Commit],
                vec![Tool::Project],
                vec![Tool::Terminal, Tool::Git],
            ],
        }
    }
}

pub(super) struct ToolRail {
    layout: RailLayout,
    active: [Option<Tool>; 3],
    pub(super) focused: Option<Tool>,
    pub(super) last_side: Slot,
}

#[derive(Clone, Copy)]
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
            active: [None; 3],
            focused: None,
            last_side: Slot::Top,
        };
        rail.open_side_panels();
        rail.focused = rail.active(Slot::Top).or(rail.active(Slot::Lower));
        rail
    }

    fn open_side_panels(&mut self) {
        for slot in [Slot::Top, Slot::Lower] {
            if self.active(slot).is_some() {
                continue;
            }
            self.active[slot as usize] = self.layout.groups[slot as usize]
                .iter()
                .copied()
                .find(|tool| matches!(tool, Tool::Commit | Tool::Project));
        }
    }

    pub(super) fn slot(&self, tool: Tool) -> Slot {
        Slot::ALL
            .into_iter()
            .find(|&slot| self.layout.groups[slot as usize].contains(&tool))
            .unwrap()
    }

    pub(super) fn active(&self, slot: Slot) -> Option<Tool> {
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

#[derive(Clone, Copy)]
struct DraggedTool {
    owner: EntityId,
    tool: Tool,
}

impl Render for DraggedTool {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        h_flex()
            .justify_center()
            .size(px(30.))
            .rounded(px(6.))
            .shadow_md()
            .bg(p.paper)
            .opacity(0.75)
            .child(icon(self.tool.glyph()).size(px(19.5)).text_color(p.ink))
    }
}

impl Workbench {
    fn save_rail(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let saved = &mut cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap()
            .rail;
        if *saved != self.rail.layout {
            saved.clone_from(&self.rail.layout);
            save_settings(w, cx);
        }
        self.rail_changed(cx);
    }

    fn rail_button(&self, tool: Tool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let (id, hint) = match tool {
            Tool::Commit => ("changes-panel", tr("Commit  ⌘0", "提交  ⌘0")),
            Tool::Project => ("files-panel", tr("Project  ⌘1", "项目  ⌘1")),
            Tool::Terminal => ("terminal", tr("Terminal  ⌥F12", "终端  ⌥F12")),
            Tool::Git => ("console", "Git"),
        };
        let active = self.tool_visible(tool, window);
        let primary = active && self.rail.focused == Some(tool);
        let owner = cx.entity_id();
        let mut button = Button::new(id)
            .when_else(
                primary,
                |el| el.primary(),
                |el| el.ghost().when(active, |el| el.bg(p.hover)),
            )
            .tooltip(hint)
            .accessibility_label(hint)
            .toggled(active)
            .with_size(px(26.))
            .size(px(30.))
            .rounded(px(6.))
            .icon(icon(tool.glyph()).text_color(if primary { p.primary_ink } else { p.muted }))
            .on_click(cx.listener(move |this, _, w, cx| this.toggle_tool(tool, w, cx)))
            .drag_over::<DraggedTool>(move |style, drag, _, _| {
                if drag.owner == owner && drag.tool != tool {
                    style.border_2().border_color(p.accent)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedTool, w, cx| {
                if drag.owner == owner && drag.tool != tool {
                    this.rail.place(drag.tool, Target::Swap(tool));
                    this.save_rail(w, cx);
                }
            }));
        button
            .interactivity()
            .on_drag(DraggedTool { owner, tool }, |drag, _, _, cx| {
                cx.new(|_| *drag)
            });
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
                                this.rail.place(tool, Target::Group(slot));
                                this.save_rail(w, cx);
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
        Button::new("more-tools")
            .ghost()
            .tooltip(tr("More", "更多"))
            .accessibility_label(tr("More", "更多"))
            .with_size(px(26.))
            .size(px(30.))
            .rounded(px(6.))
            .icon(icon(Glyph::Ellipsis).text_color(p.muted))
            .dropdown_menu(move |mut menu, _, _| {
                for (panel, glyph) in [
                    (Panel::Worktrees, Glyph::FolderGit2),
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
        let owner = cx.entity_id();
        let group = |slot: Slot| {
            v_flex().gap(px(8.)).items_center().children(
                self.rail.layout.groups[slot as usize]
                    .iter()
                    .map(|&tool| self.rail_button(tool, window, cx)),
            )
        };
        let gap = |slot: Slot| {
            h_flex()
                .id(("rail-drop", slot as usize))
                .w(px(34.))
                .justify_center()
                .rounded(px(4.))
                .drag_over::<DraggedTool>(move |style, drag, _, _| {
                    if drag.owner != owner {
                        return style;
                    }
                    let style = style.bg(p.accent_light).border_color(p.accent);
                    if slot == Slot::Bottom {
                        style.border_b_2()
                    } else {
                        style.border_t_2()
                    }
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTool, w, cx| {
                    if drag.owner == owner {
                        this.rail.place(drag.tool, Target::Group(slot));
                        this.save_rail(w, cx);
                    }
                }))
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
            .child(div().h(px(8.)))
            .child(self.more_tools(cx))
            .child(gap(Slot::Lower).flex_1().test_support())
            .child(gap(Slot::Bottom).flex_1().test_support())
            .child(group(Slot::Bottom))
            .into_any_element()
    }
}
