# Sorabbyngo Plymouth — Test-12 Validation

**Date:** 8 December 2026  
**Status:** First successful automatic Plymouth logo appearance

## Result

Test-12 successfully displayed the Sorabbyngo Plymouth logo during
automatic system boot.

This is the first confirmed appearance of the custom Sorabbyngo logo
during the normal boot process, rather than only through manual
`plymouth show-splash` testing.

## Image generation

The QCOW2 image was generated from:

`localhost/sorabbyngo-os:one-1.0-gnome-plymouth-test-11`

Image Builder was invoked with:

`--bootc-no-default-kernel-args`

This excluded the builder's default bootc kernel arguments. The generated
OSBuild manifest contained only `target-imgref` in the
`org.osbuild.bootc.install-to-filesystem` options; it contained no
`kernel-args` entry and no `console=tty0` or `console=ttyS0` references.

## Artifact validation

- Format: QCOW2
- Virtual capacity: 10 GiB
- On-disk size: approximately 2.4 GiB
- `qemu-img check`: passed; no errors found
- VM: `os-one-gnome-test-12`
- Firmware: UEFI Secure Boot
- Memory: 6 GiB
- vCPUs: 6

## Significance

The result confirms that the custom Plymouth logo can appear during
automatic boot when the Image Builder default console arguments are
excluded.

## Remaining validation

This milestone does not yet establish that every boot message is hidden
or that the complete boot experience is finalized. Further testing is
needed for:

- The guest's actual `/proc/cmdline`.
- Plymouth debug-log behavior and splash-theme selection.
- Hardware-message suppression throughout boot and shutdown.
- Repeatability across clean boots.

Test-10 and Test-11 remain diagnostic references until Test-12 has
completed further validation.
