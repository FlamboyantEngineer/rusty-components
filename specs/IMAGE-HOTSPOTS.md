# Image Hotspots

Reference: ui-components `specs/IMAGE-HOTSPOTS.md`, `labs/reference/image-hotspots.css`.

Not ported: caller attributes and hook classes, `aria-labelledby` and `aria-details`, keeping
focus on a hotspot's key across reorders (egui ids already follow the key), and the browser's own
scroll bars (the viewport draws thin overlay bars that show where it is scrolled).

## RC-IMAGE-HOTSPOTS-1 Image hotspots

- **1.1** `ImageHotspots::new(source, alt, natural, &hotspots).show(ui)` draws, top to bottom and
  8 px apart, a `ZoomControl` and the viewport: a focusable group named by `.label(…)`, 320 px tall
  (`.height(…)`, unless it is not finite and above 0), filled with the canvas color inside a 1 px
  border, with the focus halo while the
  keyboard focused it. The canvas holds the image (an image node named by `alt`; an empty `alt`
  marks it decorative) and then the hotspots.
- **1.2** At 100% the canvas fits the viewport inside its border and is never larger than the
  natural size (`natural`, in pixels); the zoom scales that fit. The zoom is the caller's
  (`.zoom(&mut f64)`) or the widget's own from 100%, which also shows for a zoom
  that is not finite and above 0, and every request shows in `zoom_requested`.
  The zoom control steps through `DEFAULT_ZOOM_LEVELS`, or the levels of `.zoom_levels(…)` for an
  image that needs a closer look; while the viewport or one of its
  hotspots has focus, `+` or `=` asks for the next level up and `-` the next level down.
  `.show_zoom_reset(true)` adds the reset
  button (100%). A canvas narrower or shorter than the viewport is centred on that axis; a larger
  one scrolls by dragging, the wheel and the arrow keys (40 px), and by the least that brings a
  hotspot that gains focus into view. The wheel scrolls the canvas to its edge, then the page
  around the viewport. A new zoom keeps the point at the
  viewport's centre in place as far as the scroll bounds allow. With `.zooms_on_wheel(true)`, the
  wheel over the viewport steps the zoom one level a notch (small touchpad deltas add up to one,
  a change of direction starting afresh), as do a pinch and the wheel with Ctrl or Cmd,
  keeping the point under the pointer in place, and does not scroll. Several images in one place
  zoom and scroll apart; `.id_salt(…)` keeps an image's own state when what comes before it
  changes.
- **1.3** Each `Hotspot` (`id`, `label`, `rect`, `pressed`, `disabled`, `tone`, `message`) draws
  one hotspot over `rect`: `x`, `y`, `width` and `height` in percent of the image from its top
  left, so it covers the same part of the image at every zoom and viewport size.
  `HotspotRect::clamped` keeps a rectangle on the image: its corner within 0 to 100, its size up
  to the far edge, a non-finite value as 0. Hotspots follow their order in the Tab order, and a
  later one draws over an earlier one.
- **1.4** A hotspot is a button named by `label`, framed by 2 px of its tone (the accent without
  one) over an 8% tone fill, 20% hovered. A press, Enter or Space reports the hotspot's `id` in
  `action` and changes nothing itself. `.pressed(bool)` makes it a toggle button stating its
  pressed state; pressed, it fills 40% inside a 2 px canvas-colored inset.
- **1.5** `.disabled(true)` keeps the hotspot in the Tab order, states it disabled, draws its
  border dashed and refuses every press.
- **1.6** `.tone(…)` colors the frame. A non-blank `.message(…)` describes the hotspot and shows
  4 px under its bottom left corner in extra-small text on the tone's fill (the surface without a
  tone), padded 2 by 6 px.
- **1.7** `status` reports the image's load: `Loading` until it loads, then `Loaded`, or `Error`
  when it fails. An empty or blank source is `Error` at once and requests nothing. A failure
  keeps the canvas and its hotspots and shows "“{alt}” could not be loaded." (the source when
  `alt` is blank) as an alert, centred in danger small text.
