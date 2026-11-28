//! A wrapping row with one `margin-left: auto` item (the artifact's `.abar`
//! and `.pgn`): the items flow onto as many lines as the width needs, and on
//! the line that holds the marked item, it and everything after it on that
//! line are pushed to the right edge.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};

use iced::{event, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

struct FlowRow<'a, M> {
    inner: Element<'a, M>,
    /// Index of the first child pushed right.
    push_from: usize,
}

/// `items` flowing in lines `gap` apart; the item at `push_from` (and the
/// rest of its line) sit at the right edge, unless it starts its line (a
/// lone item stays on the left, as in a `space-between` flex line).
pub fn flow_row<'a, M: 'a>(items: Vec<Element<'a, M>>, push_from: usize, gap: f32) -> Element<'a, M> {
    let inner = iced::widget::Row::with_children(items)
        .spacing(gap)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .wrap().into();
    Element::new(FlowRow { inner, push_from })
}

/// Moves the line holding child `from` so that its last child ends at `width`.
fn push_right(node: layout::Node, from: usize, width: f32) -> layout::Node {
    let size = node.size();
    let mut children: Vec<layout::Node> = node.children().to_vec();
    if from == 0 || from >= children.len() || children[from].bounds().x <= children[from - 1].bounds().x {
        return node;
    }
    // A line ends where the next child starts further left (it wrapped).
    let mut line_end = from;
    while line_end + 1 < children.len() && children[line_end + 1].bounds().x > children[line_end].bounds().x {
        line_end += 1;
    }
    let right = children[line_end].bounds().x + children[line_end].size().width;
    let shift = width - right;
    if shift > 0.0 {
        for c in &mut children[from..=line_end] {
            c.translate_mut(Vector::new(shift, 0.0));
        }
    }
    layout::Node::with_children(size, children)
}

impl<M> Widget<M, Theme, Renderer> for FlowRow<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.inner.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.inner.as_widget().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }
    fn layout(&self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self.inner.as_widget().layout(tree, renderer, limits);
        let width = node.size().width;
        if width.is_finite() {
            push_right(node, self.push_from, width)
        } else {
            node
        }
    }
    fn operate(&self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.inner.as_widget().operate(tree, layout, renderer, operation);
    }
    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) -> event::Status {
        self.inner.as_widget_mut().on_event(tree, event, layout, cursor, renderer, clipboard, shell, viewport)
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.inner.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.inner.as_widget_mut().overlay(tree, layout, renderer, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text;

    fn node(x: f32, y: f32) -> layout::Node {
        layout::Node::new(Size::new(50.0, 30.0)).move_to((x, y))
    }

    #[test]
    fn the_marked_line_moves_right_and_a_lone_first_item_stays() {
        let parent = layout::Node::with_children(
            Size::new(300.0, 80.0),
            vec![node(0.0, 0.0), node(58.0, 0.0), node(116.0, 0.0), node(0.0, 38.0), node(58.0, 38.0)],
        );
        let moved = push_right(parent.clone(), 1, 300.0);
        assert_eq!(moved.children()[0].bounds().x, 0.0);
        assert_eq!(moved.children()[2].bounds().x + 50.0, 300.0);
        assert_eq!(moved.children()[3].bounds().x, 0.0);
        // Child 3 starts the second line: it stays on the left.
        let kept = push_right(parent, 3, 300.0);
        assert_eq!(kept.children()[4].bounds().x, 58.0);
    }

    #[test]
    fn a_flow_row_builds_a_view() {
        let items: Vec<Element<'_, ()>> = vec![text("a").into(), text("b").into(), text("c").into()];
        let _element = flow_row(items, 1, 8.0);
    }
}
