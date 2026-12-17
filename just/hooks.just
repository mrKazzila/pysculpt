[group('hooks')]
[doc('Install repository Git hooks without replacing existing hooks')]
hooks-install:
    bash .github/hooks/manage.sh install

[group('hooks')]
[doc('Remove only Git hooks installed by hooks-install')]
hooks-uninstall:
    bash .github/hooks/manage.sh uninstall

[group('hooks')]
[doc('Show whether the repository Git hooks are connected')]
hooks-status:
    bash .github/hooks/manage.sh status
