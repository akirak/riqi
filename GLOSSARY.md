# Riqi

Riqi is a kana-kanji conversion server used by editors and other compatible applications.

## Language

**Context**:
A persistent conversion configuration for a document, represented by its current **head** over a chain of ancestor **changes**; contexts forked from the same ancestor share those changes and form a DAG.
_Avoid_: Conversation, session state

**Parent context**:
An existing **context** whose current **head** is copied to seed a new **context** at session initialization.
_Avoid_: Base session

**Head**:
The latest **change** in a **context**, determining its effective **conversion settings**.

**Change**:
An immutable modification to **conversion settings**, applied on top of its parent change.
_Avoid_: Edit, patch, event

**Conversion settings**:
The typed fields a **context** carries: its **document description** and optional default **source language** and **target language**.
_Avoid_: Config, options, preferences

**Session**:
A client's active working scope, bound to exactly one **context** for its lifetime; ephemeral.
_Avoid_: Client, worker

**Conversion request**:
A synchronous client request carrying a **context** ID, **source language**, **target language**, optional **surrounding text**, and a **body**, returning **candidates**.

**Body**:
The contiguous span of source-language text to convert in a **conversion request**.
_Avoid_: Input, query, text

**Surrounding text**:
Optional ephemeral adjacent document text, before and after the **body**, used only to disambiguate conversion and never persisted.
_Avoid_: Context, history

**Candidate**:
An object returned for a **body** carrying the converted text, a **score**, optionally a **candidate description**, and optionally its **candidate segments** when the text spans more than one segment; candidates contain no identifiers.
_Avoid_: Result, suggestion

**Candidate segment**:
A contiguous part of a **candidate**'s converted text produced by one rendered unit of the conversion path; a multi-segment **candidate** exposes them in order, each carrying a text, a **segment source**, and an optional **candidate description**, without a **score**.
_Avoid_: Token, word, piece

**Segment source**:
The contiguous slice of the **body** that a **candidate segment** converts; concatenating a **candidate**'s segment sources reproduces the **body**.
_Avoid_: Reading, original text

**Score**:
The numeric conversion score of a **candidate**; raw path cost, lower is better.
_Avoid_: Rank, confidence, probability

**Candidate description**:
An optional human-readable provenance or note attached to a **candidate** or a **candidate segment**.
_Avoid_: Annotation, metadata

**Document description**:
Free-form text in a **context**'s **conversion settings** that describes the document being edited and is available to conversion.
_Avoid_: Prompt, summary, document metadata

**Source language**:
The language tag of a **body**; defaults to the **context**'s default source language, then `ja-Hira`.

**Target language**:
The language tag of converted **candidates**; defaults to the **context**'s default target language, then `ja`.

**Dictionary**:
A lexical resource the server converts **bodies** against to produce **candidates**. User-added nouns belong to dictionaries rather than the frontend.
_Avoid_: Noun database, word list
