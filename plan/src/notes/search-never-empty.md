---
name: search-never-empty
type: gotcha
description: once a project's documents are embedded, a search lists the nearest by meaning to any words, so a test asserting a search found nothing must check a link's absence, or give the service no embedder
links:
- node:C178
- design/knowledge.md#search
- central/reef-service/tests/common/knowledge_cases.rs
- central/reef-service/src/index/query.rs
promote: true
---
C178 fuses BM25's ranking with the vectors' (`query::fused`), and the vectors rank every
document with vectors, however far from the query, so a search for a word nothing holds still
lists up to its limit. On 2026-12-03, `removals_drop_their_documents` failed at
`found(&sx, "quokka", None).await?.is_empty()` once the case gave the service a toy model: the
removed node was gone, but the search found the plan's other documents by meaning.

A service with no embedder, as every case gets unless it calls `set_embedder`, and any project
whose kept vectors aren't read yet, rank by BM25 alone, where a word nothing holds finds nothing.
A document not embedded yet is found by its words alone: a fused tie leans to BM25's ranking.

**Why:** a search by meaning has no floor, as X8 measured the fusion, so emptiness says nothing.
**How to apply:** in a case with a model set (`with_concepts`), assert `!holds(&found, link)`
for what went, or `first(&found)` for what should lead; keep `is_empty()` to cases without one.
