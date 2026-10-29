"""Check sidecars with mlcroissant (spec section 10, cross-check).

Usage: python scripts/check_croissant.py SIDECAR.json [...]

Every sidecar must load as Croissant 1.1 metadata without errors. Run in CI
with mlcroissant 1.1.x; not used at run time by the tool.
"""

import logging
import sys

import mlcroissant as mlc


def main(paths):
    logging.disable(logging.WARNING)
    failures = 0
    for path in paths:
        try:
            md = mlc.Dataset(jsonld=path).metadata
            print(f"ok   {path} ({len(md.distribution)} distribution, {len(md.ctx.issues.warnings)} warnings)")
        except Exception as e:  # mlcroissant raises ValidationError with all issues
            failures += 1
            print(f"FAIL {path}: {str(e)[:2000]}")
    print(f"{failures} failure(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
