// Colored plots for the recolor golden images: lines in saturated colors, filled bars,
// a hue strip, gray text and a light-gray panel. Build:
//   typst compile tests/fixtures/src/color-plots.typ tests/fixtures/color-plots.pdf
#set document(title: "Color Plots", author: "Quire")
#set page(paper: "us-letter", margin: 0.8in)
#set text(size: 11pt)

= Colored plots

Black body text, #text(fill: gray)[gray text], #text(fill: red)[red text] and #text(fill: blue)[blue text].

#let plot(w, h) = {
  let pts(f, n) = {
    let p = range(n + 1).map(i => {
      let x = i / n
      (x * w, h - f(x) * h)
    })
    (curve.move(p.first()), ..p.slice(1).map(q => curve.line(q)))
  }
  box(width: w, height: h, fill: rgb("#f2f2f2"), stroke: 0.5pt + black, {
    place(curve(stroke: 2pt + red, ..pts(x => x * x, 40)))
    place(curve(stroke: 2pt + blue, ..pts(x => calc.sqrt(x), 40)))
    place(curve(stroke: 2pt + green.darken(20%), ..pts(x => 0.5 + 0.4 * calc.sin(x * 12.0), 80)))
  })
}
#plot(5in, 2.5in)

Figure 1: three series.

#let bars = (
  (0.9, red), (0.6, orange), (0.75, yellow.darken(10%)), (0.4, green), (0.8, blue), (0.55, purple),
)
#box(width: 5in, height: 2in, stroke: 0.5pt + black, {
  for (i, (v, c)) in bars.enumerate() {
    place(dx: 0.3in + i * 0.75in, dy: 2in - v * 2in, rect(width: 0.5in, height: v * 2in, fill: c))
  }
})

Figure 2: bars.

#box(width: 5in, height: 0.4in, {
  for i in range(60) {
    place(dx: i * 5in / 60, rect(width: 5in / 60 + 0.5pt, height: 0.4in, fill: color.hsv(i * 6deg, 90%, 90%)))
  }
})

Figure 3: a hue strip.
