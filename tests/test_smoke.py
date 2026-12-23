"""smoke tests for the scaffold."""

import mynas


def test_version():
    assert mynas.__version__ == "0.1.15"
