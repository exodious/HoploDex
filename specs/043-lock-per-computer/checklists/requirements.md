# Specification Quality Checklist: Locking Is a Setting of This Computer

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-18
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- This project's specs name files, settings and earlier requirements where the behaviour is defined by them (003 FR-034 and so on); that is the house style, not an implementation leak.
- The three unasked defaults are listed under Clarifications for the owner to judge: the choice saves at once, a new installation gets no notice, and an unknown time reads as the default. The notice and release-note wording is proposed for approval.
- No new limit is added: the idle times, the default and the screen-lock default are the owner's decided values.

## Analysis (`/speckit-analyze`, 2026-12-18)

Checked spec.md, plan.md, research.md, data-model.md, contracts and tasks.md against each other and the code they cite.

- Every FR has a task: FR-001 to FR-003 T009; FR-004 to FR-008 T011, T012, T014; FR-009 to FR-012 T015, T016; FR-013 T009, T010, T017; FR-014 to FR-017 T008, T018; FR-018 T019. Every story has a test in Phase 1.
- Fixed: US2-6 and the contract disagreed about a failed file write (the file layer logs and doesn't report); both now say so.
- Fixed: the plan first said the install calls would pass the settings; every open path goes through `lifecycle::prepare`, which already holds `MachineSettings`, so only `prepare` changes.
- No spec text names another product; the older-version outcome is stated in desktop terms (FR-018's note, spec US4-3).
- Open for the owner: the three unasked defaults and the notice and release-note wording.
