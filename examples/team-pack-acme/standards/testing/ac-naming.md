# Test names carry the AC id

Name each test after the acceptance criterion it proves, e.g. `test("AC-02 rejects empty title", …)`
or `func TestAC02_RejectsEmptyTitle`. One AC may have several tests; every AC needs at least one.

Why: `nexum verify` traces `test:<name>` mappings to real tests; reviewers can jump from AC to proof.
