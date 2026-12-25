# Scroll region

`ScrollRegion` follows ui-components' Scroll Region: an area that scrolls on its own, with
egui's own bars or thin overlay bars, an overview of marks beside the vertical bar, edge
distances and fades, edge events, sticking to the bottom, and a scroll spy.

## RC-SCROLL-REGION-1 Region

- **1.1** `ScrollRegion::new(id_salt)` wraps `egui::ScrollArea`; `id_salt` keeps its position.
  `axis` scrolls vertically (the default), horizontally, both ways or not at all; `max_height` and
  `max_width` bound the viewport.
- **1.2** `scrollbar` chooses egui's own bars (`Native`, the default) or thin bars drawn over the
  content that take no room (`Overlay`).
- **1.3** The response reports the viewport, the content size, the offset and which axes overflow.
- **1.4** `scroll_to(offset)` scrolls the region to `offset` that frame, as following a link or
  restoring a position does. An offset past an end, or infinity, scrolls to that end, and the
  region rests where a jump put it until the reader scrolls.

## RC-SCROLL-REGION-2 Overlay bars

- **2.1** Each overflowing axis gets an 8 px track inset 2 px from its edge and kept 12 px clear of
  the other track; its thumb is at least 24 px long, `border_strong` at 0.6 opacity (1 while
  hovered, dragged or focused), `radius_sm`.
- **2.2** A thumb is a `ScrollBar` node named "Scroll vertically" or "Scroll horizontally", with its
  orientation, value range and position.
- **2.3** A focused thumb scrolls 40 px per arrow along its axis, a viewport per Page Up or Page
  Down, and to either end with Home and End.
- **2.4** Dragging a thumb scrolls in proportion to the content, from where the drag began: past an
  end and back, the thumb meets the pointer again.
- **2.8** `scrollbar_visibility`: `Auto` (the default) and `Always` keep the bars shown, `Scroll`
  shows them from a scroll until `hide_delay` (0.6 s) passes without one, `Hover` while the
  pointer is over the region and while scrolling.
- **2.9** A press on the track beside the thumb pages toward the pointer.

## RC-SCROLL-REGION-3 Overview

- **3.1** `overview_layer(name, markers)` adds named layers of `OverviewMarker`s (content top,
  height, color, priority), drawn beside the vertical bar: 6 px wide with native bars, 8 px with
  overlay bars, inset 2 px, at 0.5 opacity.
- **3.2** Within a layer, the marker with the lowest priority wins a shared pixel; every marker
  covers at least two pixels.
- **3.3** Layers that share a pixel mix in equal parts, in name order; adjacent pixels of one color
  join into one segment (`overview_segments`).

## RC-SCROLL-REGION-4 Edges and spy

- **4.1** `edges` reports how far the content reaches past each edge, in whole pixels capped at 64
  (`EDGE_DISTANCE_CAP`).
- **4.2** `scrolling` holds from a scroll until the hide delay passes without one; `hovering`
  while the pointer is over the region.
- **4.3** `top_reached` and `bottom_reached` report a scroll that brought the viewport to an edge
  from away from it, once each time. Content added to a region resting at its end, which
  `stick_to_bottom` then follows, reports nothing.
- **4.4** `stick_to_bottom` keeps the newest content in view while the reader stays at the bottom.
  The overlay bar (its thumb, its track and its keys) and `scroll_to` leave the bottom as the
  wheel does; the region sticks again once it is back there.
- **4.5** `scroll_spy(tops, offset, range, spy_offset)` returns the last item whose top has reached
  `spy_offset` below the viewport's top, the first before any has, and the last once the viewport
  is scrolled to its end.
- **4.6** `edge_fades` fades the edges the content reaches past, up to 8 px deep, in a tint of the
  text color over the surface.

## RC-SCROLL-REGION-5 Fingers

- **5.1** A finger's drag that starts on content which pans itself (overflowing code, a zoomed
  chart or image, a code editor, a swiping carousel) scrolls the page around it when it goes
  mostly along an axis the content does not move along, as `touch-action: pan-y` leaves it to the
  page in ui-components. A mouse drag stays with the content.

## Not ported

Columns, `overscroll`, `clip`, `fill` and `grow`, the header inset, the standalone Scroll Overview,
the content lift and scroll restoration through storage. egui's native bars float and show while
hovered.
