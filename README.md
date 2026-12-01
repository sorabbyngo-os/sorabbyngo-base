# Sorabbyngo Base

**The base operating-system foundation for Sorabbyngo OS**

Sorabbyngo Base defines the foundational system image, platform configuration,
system identity, package composition, and base-level integration used by
Sorabbyngo OS.

It provides the foundation on which the Sorabbyngo desktop, system services,
hardware interfaces, security components, and application environment operate.

## Responsibilities

Sorabbyngo Base owns:

- Base operating-system image definitions.
- First-party system identity and branding.
- Base package composition and image configuration.
- System-level defaults and presets.
- Integration of foundational operating-system components.
- Base image preparation and validation.

Individual Sorabbyngo components retain their own implementation and
architectural responsibilities. The base image brings the required system
foundation together without replacing those components.

## Current technical foundation

The current image is built using Fedora bootc as its underlying Linux
foundation.

Sorabbyngo Base adds Sorabbyngo-specific identity, configuration, package
selection, system presets, and image customizations on top of that foundation.

The underlying distribution is an implementation foundation, not the
identity or long-term architectural boundary of Sorabbyngo OS.

## Repository structure

- `images/` — Base image definitions and package selections.
- `overlays/` — Sorabbyngo-specific system identity and configuration.
- `presets/` — System service and desktop presets.
- `packaging/` — Locally maintained packages and packaging resources.
- `sources/` — Source and version information.
- `docs/` — Base-system design and technical documentation.

## Design principles

- **System ownership:** Sorabbyngo-specific identity and configuration remain
  under Sorabbyngo control.
- **Clear boundaries:** The base image provides the foundation; individual
  components own their respective functionality.
- **Reproducibility:** Image composition and configuration should be
  reviewable and repeatable.
- **Security:** Package sources, signing, and image configuration must be
  handled deliberately.
- **Maintainability:** The base should remain understandable and avoid
  unnecessary duplication of component responsibilities.

## Project status

Sorabbyngo Base is under active development. Its image definitions,
package composition, and system integration are evolving alongside the
wider Sorabbyngo OS architecture.

## Relationship to Sorabbyngo OS

Sorabbyngo Base is the system foundation. It works alongside AION, Vanta,
Chameha, ObjectSpace, Byngonet, Sentinel, Cyberwall, HAL, SorabbyngoFS,
and the other components of Sorabbyngo OS.

It does not replace their responsibilities or define their internal
implementation.
