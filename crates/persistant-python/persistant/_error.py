# SPDX-License-Identifier: MIT OR Apache-2.0


class PersistAntError(Exception):
    """A failure from the library: `kind`, plus that kind's fields as attributes."""

    def __init__(self, kind: str, message: str, **fields):
        super().__init__(message)
        self.kind = kind
        self.__dict__.update(fields)
