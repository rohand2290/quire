// Writes tests/fixtures/locked.pdf: rotated.pdf encrypted with the user password "quire".
// Run from the repository root: swift tests/fixtures/src/make_locked.swift
import Foundation
import PDFKit

let source = URL(fileURLWithPath: "tests/fixtures/rotated.pdf")
let out = URL(fileURLWithPath: "tests/fixtures/locked.pdf")
guard let doc = PDFDocument(url: source),
      doc.write(to: out, withOptions: [.userPasswordOption: "quire", .ownerPasswordOption: "quire-owner"])
else { fatalError("cannot write \(out.path)") }
