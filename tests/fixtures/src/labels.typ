// Roman page labels (i-iii) for front matter, then arabic (1-3).
// Build: typst compile labels.typ ../labels.pdf
#set page(paper: "us-letter", numbering: "i")
#counter(page).update(1)
= Preface
Front matter page i.
#pagebreak()
Front matter page ii.
#pagebreak()
Front matter page iii.
#set page(numbering: "1")
#counter(page).update(1)
= Chapter One
Body page 1.
#pagebreak()
Body page 2.
#pagebreak()
Body page 3.
