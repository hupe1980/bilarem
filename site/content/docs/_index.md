+++
title = "Documentation"
description = "Guides to bilarem and the BilAReM rules behind it: lost energy for wind, solar and dispatchable plants, methods, balancing and deadlines of Redispatch 2.0."
sort_by = "weight"
template = "section.html"
page_template = "page.html"
+++

bilarem computes the quantities of **Redispatch 2.0 settlement** in Germany: the lost
energy of a plant in each quarter hour of a measure, the method that applies to it, and the
deadlines around it, after the Bundesnetzagentur's BilAReM rules (BK6-23-241). These guides
explain what the type signatures cannot: the background of each rule, the text behind it,
and the decisions where the text leaves room. The complete API is on
[docs.rs/bilarem](https://docs.rs/bilarem).

**Start** with the first settlement of a measure, or settle from files without Rust.
**Concepts** are the four ideas the rest builds on: time, the shape of every formula, results and errors, and which method applies.
**Rules** walk through chapter 3 by plant type. **Process** covers balancing and deadlines.
**Reference** holds the readings, the design and the vocabulary.
