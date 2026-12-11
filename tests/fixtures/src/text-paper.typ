// Two-column paper with headings (PDF outline), citations, figures, tables,
// numbered equations, theorems and internal links. Build: typst compile text-paper.typ ../text-paper.pdf
#set document(title: "Fixture Paper", author: "Quire")
#set page(paper: "us-letter", margin: 0.8in, columns: 2, numbering: "1")
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")
#set text(size: 10pt)
#let theorem-counter = counter("theorem")
#let theorem(body) = block[
  #theorem-counter.step()
  *Theorem #context theorem-counter.display().* #body
]

#place(top + center, scope: "parent", float: true)[
  #text(18pt)[*A Fixture Paper for Testing a PDF Reader*] \
  Quire Test Suite
]

= Introduction <intro>
Readers jump between citations [1], figures and equations constantly.
Prior work [2] measured this, and [3] proposed reference previews.
See @fig-plot for the setup and Equation (1) for the model, discussed in @method.
#lorem(120)

= Method <method>
The model is
$ E = m c^2 $ <eq-energy>
and its discrete form is
$ sum_(k=1)^n k = (n(n+1)) / 2 $ <eq-sum>
#theorem[Every bounded monotone sequence converges.]
#lorem(150)

#figure(rect(width: 100%, height: 1.2in, fill: luma(220))[Plot placeholder],
  caption: [A placeholder plot.]) <fig-plot>

#figure(table(columns: 3, [a], [b], [c], [1], [2], [3]),
  caption: [Some numbers.]) <tab-nums>

== Details
As shown in Figure 1 and Table 1, and by Theorem 1, Eq. (2) holds.
#lorem(200)

= Results
#lorem(250)
Further reading is at #link("https://example.com/quire")[example.com].

= References
[1] A. Author. A paper about reading. 2020.

[2] B. Author. Measuring jumps. 2021.

[3] C. Author. Previews of references. 2022.
