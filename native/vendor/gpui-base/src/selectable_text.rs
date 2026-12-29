use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, HighlightStyle,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString, StyledText, Subscription, TextLayout, TextStyleRefinement, Window,
};

use crate::text_selection::press_on_text;
use crate::{
    TextSelectionHandle, TextSelectionRegistration, TextSelectionRun, text::RevealHandlerFn,
};

/// Plain text that participates in the window-scoped [`TextSelection`](crate::TextSelection).
///
/// Use [`Self::new`] for an independent run, or [`Self::with_handle`] when
/// several elements form one selectable document.
///
/// Applications must render one [`crate::TextSelectionLayer`] above their
/// content and call [`crate::init`] during startup. Selection and copy then
/// work without depending on `gpui-component`.
pub struct SelectableText {
    id: ElementId,
    handle: Option<TextSelectionHandle>,
    text: SharedString,
    styled_text: StyledText,
    /// LIMUSIC: what draws the text instead of `styled_text`, and its layout.
    inner: Option<(AnyElement, TextLayout)>,
    document_order: Option<u64>,
    text_style: Option<TextStyleRefinement>,
    selection_color: Option<Hsla>,
    reveal_range: Option<Range<usize>>,
    reveal_handler: Option<Box<RevealHandlerFn>>,
}

/// The range last revealed by a [`SelectableText`], so a reveal only runs
/// when the requested range changes.
struct RevealedRange(Range<usize>);

impl SelectableText {
    /// Creates a run that owns its own selection.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self::build(id.into(), None, text.into())
    }

    /// Creates a run that joins the document `handle` belongs to.
    pub fn with_handle(
        id: impl Into<ElementId>,
        handle: TextSelectionHandle,
        text: impl Into<SharedString>,
    ) -> Self {
        Self::build(id.into(), Some(handle), text.into())
    }

    fn build(id: ElementId, handle: Option<TextSelectionHandle>, text: SharedString) -> Self {
        let document_order = handle.as_ref().map(|_| 0);
        Self {
            id,
            handle,
            styled_text: StyledText::new(text.clone()),
            text,
            inner: None,
            // LIMUSIC: in paint order, as a `TextView`: with no order of its own, every text in the
            // window joined a selection across two of them.
            document_order,
            text_style: None,
            selection_color: None,
            reveal_range: None,
            reveal_handler: None,
        }
    }

    /// LIMUSIC: `text` drawn by an element of its own, one with links in it say (an
    /// `InteractiveText`), whose glyphs are `layout`'s.
    pub fn over(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        layout: TextLayout,
        inner: impl IntoElement,
    ) -> Self {
        let mut this = Self::new(id, text);
        this.inner = Some((inner.into_any_element(), layout));
        this
    }

    /// Places this run in reading order among the others sharing its handle.
    pub fn document_order(mut self, order: u64) -> Self {
        self.document_order = Some(order);
        self
    }

    /// Places an independent run in paint order alongside selectable `TextView`s.
    ///
    /// Use this with [`Self::new`] when the window mixes text renderers.
    /// For runs sharing a handle, use [`Self::document_order`] to set their order.
    pub fn in_paint_order(mut self) -> Self {
        self.document_order = None;
        self
    }

    /// Sets the text style the run is laid out and painted with.
    pub fn text_style(mut self, style: TextStyleRefinement) -> Self {
        self.text_style = Some(style);
        self
    }

    /// Styles ranges of the text, such as the matches of a search, as
    /// [`StyledText::with_highlights`] does. The ranges are UTF-8 offsets, in
    /// order and without overlap.
    pub fn highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        self.styled_text = self.styled_text.with_highlights(highlights);
        self
    }

    /// Overrides the selection background, which defaults to the theme's
    /// `colors.selection` token.
    pub fn selection_color(mut self, color: Hsla) -> Self {
        self.selection_color = Some(color);
        self
    }

    /// Request that the visual line containing the start of this UTF-8 byte
    /// range scroll into view. The line is revealed once when the range is
    /// first supplied or changes, matching `TextViewState::reveal_range`, so
    /// the user can scroll away afterwards. Invalid ranges are ignored.
    pub fn reveal_range(mut self, range: Range<usize>) -> Self {
        self.reveal_range = Some(range);
        self
    }

    /// Receive the requested line's bounds in window coordinates during
    /// prepaint, for containers that manage scrolling through a custom handle.
    /// Without a handler, the element requests GPUI autoscroll.
    pub fn on_reveal(
        mut self,
        handler: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reveal_handler = Some(Box::new(handler));
        self
    }

    fn reveal(
        &self,
        global_id: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (Some(range), Some(global_id)) = (self.reveal_range.as_ref(), global_id) else {
            return;
        };
        if self.text.get(range.clone()).is_none() {
            return;
        }
        let changed = window.with_element_state(global_id, |revealed: Option<RevealedRange>, _| {
            let changed = revealed.is_none_or(|revealed| revealed.0 != *range);
            (changed, RevealedRange(range.clone()))
        });
        if !changed {
            return;
        }
        let layout = self.styled_text.layout();
        let Some(position) = layout.position_for_index(range.start) else {
            return;
        };
        let line = Bounds::new(
            gpui::point(bounds.left(), position.y),
            gpui::size(bounds.size.width, layout.line_height()),
        );
        if let Some(handler) = self.reveal_handler.as_ref() {
            handler(line, window, cx);
        } else {
            window.request_autoscroll(line);
        }
    }

    fn register_selection(
        &self,
        hitbox: Hitbox,
        bounds: Bounds<Pixels>,
        handle: &TextSelectionHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let registration = TextSelectionRegistration::new(hitbox, bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(handle, window, cx);
        let registration = match self.document_order {
            Some(order) => registration.with_document_order(order),
            None => registration.in_paint_order(),
        };
        handle.register(registration, window, cx);
    }

    fn paint_selection(
        layout: &gpui::TextLayout,
        range: Range<usize>,
        color: Hsla,
        window: &mut Window,
    ) {
        // LIMUSIC: drawn as `TextView` draws it. From the start's place to the end's, right-to-left text
        // showed nothing (its end is on the left).
        let align = window.text_style().text_align;
        let clip = window.content_mask().bounds;
        crate::text::paint_selected(layout, align, range, clip, |rect| {
            window.paint_quad(gpui::fill(rect, color))
        });
    }
}

/// What a run that owns its selection keeps between frames.
struct OwnedSelection {
    handle: TextSelectionHandle,
    // A drag changes the selection without a frame of its own.
    _refresh: Subscription,
}

impl Element for SelectableText {
    type RequestLayoutState = TextSelectionHandle;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let handle = self.handle.clone().unwrap_or_else(|| {
            window.with_element_state(
                global_id.expect("SelectableText must have a stable element id"),
                |retained: Option<OwnedSelection>, window| {
                    let retained = retained.unwrap_or_else(|| {
                        let handle = TextSelectionHandle::new(self.text.clone(), cx);
                        // LIMUSIC: a field that keeps the focus keeps Ctrl+C for itself.
                        handle.focus_with(
                            |window, cx| {
                                if window.context_stack().iter().any(|c| c.contains("Input")) {
                                    window.blur(cx);
                                }
                            },
                            cx,
                        );
                        let refresh = handle.refresh_window_on_change(window, cx);
                        OwnedSelection {
                            handle,
                            _refresh: refresh,
                        }
                    });
                    (retained.handle.clone(), retained)
                },
            )
        });
        if let Some((inner, _)) = &mut self.inner {
            return (inner.request_layout(window, cx), handle);
        }
        let (layout_id, ()) = if let Some(style) = self.text_style.clone() {
            window.with_text_style(Some(style), |window| {
                self.styled_text
                    .request_layout(global_id, inspector_id, window, cx)
            })
        } else {
            self.styled_text
                .request_layout(global_id, inspector_id, window, cx)
        };
        (layout_id, handle)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // LIMUSIC: the hitbox goes under an inner element's own, so its links keep their pointer.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        match &mut self.inner {
            Some((inner, _)) => {
                inner.prepaint(window, cx);
            }
            None => self
                .styled_text
                .prepaint(global_id, inspector_id, bounds, &mut (), window, cx),
        }
        if self.document_order.is_some() {
            self.register_selection(hitbox.clone(), bounds, handle, window, cx);
        }
        self.reveal(global_id, bounds, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.document_order.is_none() {
            // TextViews register during paint, so register in the same phase.
            self.register_selection(hitbox.clone(), bounds, handle, window, cx);
        }
        let layout = match &self.inner {
            Some((_, layout)) => layout.clone(),
            None => self.styled_text.layout().clone(),
        };
        // LIMUSIC: text cut to its box is selected as it is drawn.
        let run = if layout.len() == self.text.len() {
            TextSelectionRun::new(self.text.clone(), layout.clone(), bounds)
        } else {
            TextSelectionRun::new(layout.text(), layout.clone(), bounds).cut_from(self.text.clone())
        };
        let copy_text_before = handle.projected_copy_text(cx);
        let order = self.document_order.unwrap_or_default();
        let projection = handle.update_runs(&[run.with_document_order(order)], cx);
        if copy_text_before != handle.projected_copy_text(cx) {
            window.refresh();
        }
        let color = self
            .selection_color
            .unwrap_or_else(|| crate::Theme::global(cx).tokens.colors.selection);
        for range in projection.ranges().iter().flatten().cloned() {
            Self::paint_selection(&layout, range, color, window);
        }
        // LIMUSIC: see `press_on_text`.
        let hitbox = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                press_on_text(event, window, cx);
            }
        });
        if let Some((inner, _)) = &mut self.inner {
            inner.paint(window, cx);
            return;
        }
        self.styled_text.paint(
            global_id,
            inspector_id,
            bounds,
            &mut (),
            &mut (),
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        AppContext as _, Bounds, Context, IntoElement, Modifiers, MouseButton, ParentElement as _,
        Render, Styled as _, TestAppContext, Window, div, point, px, size,
    };

    use super::SelectableText;
    use crate::{TextSelection, TextSelectionHandle, TextSelectionLayer};

    struct SelectableTextTestView;

    impl Render for SelectableTextTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(TextSelectionLayer).child(
                div()
                    .w(px(240.))
                    .h(px(32.))
                    .child(SelectableText::new("local", "alpha beta")),
            )
        }
    }

    #[gpui::test]
    fn explicit_handle_constructor_preserves_document_contract(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let handle = TextSelectionHandle::new("alpha beta", cx);
            let _ = SelectableText::with_handle("plain", handle, "alpha beta").document_order(42);
        });
    }

    #[gpui::test]
    fn local_handle_participates_in_window_selection(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| SelectableTextTestView);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });

        cx.simulate_mouse_down(
            gpui::point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            gpui::point(px(220.), px(12.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            gpui::point(px(220.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(TextSelection::selected_text(window, cx), "alpha beta");
        });
    }

    struct FixedOrderTextView;

    impl Render for FixedOrderTextView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(TextSelectionLayer).children(
                [("start", 0), ("third", 2), ("second", 1), ("end", 3)]
                    .into_iter()
                    .map(|(text, order)| {
                        div()
                            .h(px(32.))
                            .child(SelectableText::new(text, text).document_order(order))
                    }),
            )
        }
    }

    #[gpui::test]
    fn explicit_document_order_still_overrides_paint_order(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| FixedOrderTextView);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });

        let start = point(px(1.), px(12.));
        let end = point(px(220.), px(108.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(
                TextSelection::selected_text(window, cx),
                "start\nsecond\nthird\nend"
            );
        });
    }

    struct HighlightedTestView;

    impl Render for HighlightedTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mark = gpui::HighlightStyle {
                background_color: Some(gpui::red()),
                font_weight: Some(gpui::FontWeight::BOLD),
                ..Default::default()
            };
            div().size_full().child(TextSelectionLayer).child(
                div()
                    .w(px(240.))
                    .h(px(32.))
                    .child(SelectableText::new("local", "alpha beta").highlights([(6..10, mark)])),
            )
        }
    }

    #[gpui::test]
    fn highlighted_text_selects_and_copies_as_plain_text(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| HighlightedTestView);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });

        cx.simulate_mouse_down(
            gpui::point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            gpui::point(px(220.), px(12.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            gpui::point(px(220.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(TextSelection::selected_text(window, cx), "alpha beta");
        });
    }

    struct RevealTestView {
        first: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
        last: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
        invalid: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
    }

    impl Render for RevealTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let text = "é alpha beta gamma delta epsilon";
            let reveal = |id, range, observed: Rc<Cell<_>>| {
                div().w(px(80.)).child(
                    SelectableText::new(id, text)
                        .reveal_range(range)
                        .on_reveal(move |bounds, _, _| observed.set(Some(bounds))),
                )
            };
            div()
                .flex()
                .items_start()
                .child(TextSelectionLayer)
                .child(reveal("first", 0..2, self.first.clone()))
                .child(reveal("last", 26..33, self.last.clone()))
                .child(reveal("invalid", 1..2, self.invalid.clone()))
        }
    }

    #[gpui::test]
    fn reveal_reports_the_wrapped_line_and_ignores_invalid_utf8(cx: &mut TestAppContext) {
        let first = Rc::new(Cell::new(None));
        let last = Rc::new(Cell::new(None));
        let invalid = Rc::new(Cell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| RevealTestView {
            first: first.clone(),
            last: last.clone(),
            invalid: invalid.clone(),
        });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });

        let first = first.get().expect("first line bounds");
        let last = last.get().expect("last line bounds");
        assert!(last.top() >= first.bottom());
        assert_eq!(last.size.height, first.size.height);
        assert_eq!(invalid.get(), None);
    }

    #[gpui::test]
    fn reveal_runs_once_per_range(cx: &mut TestAppContext) {
        let first = Rc::new(Cell::new(None));
        let last = Rc::new(Cell::new(None));
        let invalid = Rc::new(Cell::new(None));
        let (view, cx) = cx.add_window_view(|_, _| RevealTestView {
            first: first.clone(),
            last: last.clone(),
            invalid: invalid.clone(),
        });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        assert!(first.take().is_some());

        // Redrawing with the same range must not reveal again.
        cx.update(|window, cx| {
            view.update(cx, |_, cx| cx.notify());
            let _ = window.draw(cx);
        });
        assert_eq!(first.get(), None);
    }

    struct CachedText {
        renders: Rc<Cell<usize>>,
    }

    impl Render for CachedText {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            SelectableText::new("local", "alpha beta")
        }
    }

    struct CachedTextParent {
        text: gpui::Entity<CachedText>,
    }

    impl Render for CachedTextParent {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(TextSelectionLayer).child(
                gpui::AnyView::from(self.text.clone())
                    .cached(gpui::StyleRefinement::default().w(px(240.)).h(px(32.))),
            )
        }
    }

    #[gpui::test]
    fn a_drag_redraws_the_text_before_the_button_is_released(cx: &mut TestAppContext) {
        let renders = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let renders = renders.clone();
            move |_, cx| CachedTextParent {
                text: gpui::AppContext::new(cx, |_| CachedText { renders }),
            }
        });
        let draw = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                let _ = window.draw(cx);
            });
        };
        draw(cx);
        let before = renders.get();
        draw(cx);
        assert_eq!(
            renders.get(),
            before,
            "the text is cached while nothing changes"
        );

        cx.simulate_mouse_down(
            gpui::point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        draw(cx);
        let pressed = renders.get();
        cx.simulate_mouse_move(
            gpui::point(px(220.), px(12.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        draw(cx);
        assert!(
            renders.get() > pressed,
            "the selection is drawn as the pointer moves"
        );
    }

    /// LIMUSIC: names side by side, a title too long for its box, and blank room under them.
    struct NamesTestView;

    impl Render for NamesTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let inner = gpui::StyledText::new("body");
            let layout = inner.layout().clone();
            div()
                .size_full()
                .child(TextSelectionLayer)
                .child(
                    div()
                        .flex()
                        .h(px(30.))
                        .child(div().flex_none().child(SelectableText::new("a", "Mara")))
                        .child(div().flex_none().child(SelectableText::new("and", " & ")))
                        .child(div().flex_none().child(SelectableText::new("b", "Tobin"))),
                )
                .child(
                    div()
                        .w(px(80.))
                        .h(px(30.))
                        .truncate()
                        .child(SelectableText::new(
                            "long",
                            "A title far too long for its box",
                        )),
                )
                .child(
                    div()
                        .h(px(30.))
                        .child(SelectableText::over("over", "body", layout, inner)),
                )
        }
    }

    #[gpui::test]
    fn names_cut_text_and_inner_elements_copy_whole(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| NamesTestView);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        let mut drag = |from: (f32, f32), to: (f32, f32)| {
            let at = |p: (f32, f32)| gpui::point(px(p.0), px(p.1));
            let held = Some(MouseButton::Left);
            cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(at(to), held, Modifiers::default());
            cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
            cx.update(|window, cx| {
                let _ = window.draw(cx);
                TextSelection::selected_text(window, cx)
            })
        };
        assert_eq!(drag((1., 10.), (600., 10.)), "Mara & Tobin");
        assert_eq!(
            drag((1., 40.), (79., 40.)),
            "A title far too long for its box"
        );
        assert_eq!(drag((1., 70.), (300., 70.)), "body");
        assert_eq!(drag((1., 200.), (300., 10.)), "", "a press off the text");
    }

    struct CopyCallbackTestView {
        handle: TextSelectionHandle,
    }

    impl Render for CopyCallbackTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(TextSelectionLayer)
                .child(SelectableText::new("local", "alpha beta"))
                .child(SelectableText::with_handle(
                    "custom",
                    self.handle.clone(),
                    "gamma",
                ))
        }
    }

    #[gpui::test]
    fn paint_does_not_resolve_window_selected_text(cx: &mut TestAppContext) {
        let copies = Rc::new(Cell::new(0));
        let handle = cx.update(|cx| {
            let handle = TextSelectionHandle::new("gamma", cx);
            let copies = copies.clone();
            handle.copy_with(
                move |_| {
                    copies.set(copies.get() + 1);
                    "gamma".into()
                },
                cx,
            );
            handle.set_local_selection(true, cx);
            handle
        });
        let (_, cx) = cx.add_window_view(|_, _| CopyCallbackTestView { handle });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        copies.set(0);

        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });

        assert_eq!(copies.get(), 0);
    }

    /// A selectable line, and under it a control that acts on the selection,
    /// drawn by a view of its own: cached when `cached`.
    struct ControlTestView {
        control: gpui::Entity<ControlView>,
        cached: bool,
    }

    struct ControlView {
        renders: Rc<Cell<usize>>,
    }

    impl Render for ControlView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use crate::ElementExt as _;
            self.renders.set(self.renders.get() + 1);
            div().w(px(60.)).h(px(20.)).keep_text_selection("control")
        }
    }

    impl Render for ControlTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let control = gpui::AnyView::from(self.control.clone());
            let control = if self.cached {
                control
                    .cached(gpui::StyleRefinement::default().w(px(60.)).h(px(20.)))
                    .into_any_element()
            } else {
                control.into_any_element()
            };
            div()
                .size_full()
                .child(TextSelectionLayer)
                .child(
                    div()
                        .w(px(240.))
                        .h(px(32.))
                        .child(SelectableText::new("local", "alpha beta")),
                )
                .child(control)
        }
    }

    fn press(position: gpui::Point<gpui::Pixels>, cx: &mut gpui::VisualTestContext) {
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    }

    fn select_line(cx: &mut gpui::VisualTestContext) {
        cx.simulate_mouse_down(
            point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(220.), px(12.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            point(px(220.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(TextSelection::selected_text(window, cx), "alpha beta");
        });
    }

    fn selected(cx: &mut gpui::VisualTestContext) -> String {
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            TextSelection::selected_text(window, cx)
        })
    }

    #[gpui::test]
    fn a_press_on_an_element_marked_keep_text_selection_keeps_it(cx: &mut TestAppContext) {
        for cached in [false, true] {
            let renders = Rc::new(Cell::new(0));
            let (view, cx) = cx.add_window_view(|_, cx| ControlTestView {
                control: cx.new(|_| ControlView {
                    renders: renders.clone(),
                }),
                cached,
            });
            cx.update(|window, cx| {
                let _ = window.draw(cx);
            });
            select_line(cx);
            // drawn again: a cached control is replayed, not drawn
            let drawn = renders.get();
            view.update(cx, |_, cx| cx.notify());
            assert_eq!(selected(cx), "alpha beta");
            assert_eq!(renders.get() == drawn, cached);

            press(point(px(30.), px(42.)), cx);
            assert_eq!(selected(cx), "alpha beta", "cached: {cached}");
            // beside the control, the press clears it as before
            press(point(px(120.), px(42.)), cx);
            assert_eq!(selected(cx), "", "cached: {cached}");
        }
    }
}
