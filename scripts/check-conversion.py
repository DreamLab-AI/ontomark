"""Offline comparison controls. Pass a built meta-ontology executable and use its Lean toolchain."""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / 'crates/rdfs-certificate/tests/conversion'
# Expected reader behaviour at gogoymh/meta-ontology-lean acca817. These are
# regression observations, never approvals of the example mappings.
CASES = {
    # name: converted terms, name alignments, losses, proofs, countermodels
    'explicit': (3, 0, 0, 5, 0),
    'lost': (3, 0, 1, 2, 1),
    'renamed': (2, 0, 1, 2, 1),
    'moved': (3, 3, 0, 4, 0),
}


def run(tool, mode, name, code, directory):
    output = directory / f'{mode}-{name}.json'
    result = subprocess.run([tool, mode, FIXTURES / 'base.ttl', FIXTURES / f'{name}.ttl',
                             '-o', output], cwd=directory)
    if result.returncode != code:
        raise ValueError(f'{name} {mode} exited {result.returncode}, expected {code}')
    return json.loads(output.read_bytes())


def compare(tool, directory):
    for name, expected in CASES.items():
        code = int(expected[2] > 0)
        report = run(tool, 'conversion', name, code, directory)
        kernel = report['kernel']
        observed = (report['converted']['terms'], report['aligned_by_name'], report['lost'],
                    kernel['proofs'], kernel['countermodels'])
        if observed != expected or any((report['added'], report['original_undecided'],
                                        report['converted_undecided'], kernel['axiom_audit_refused'])):
            raise ValueError(f'{name} conversion changed: {observed}')
        version = run(tool, 'semdiff', name, code, directory)
        if version['verdict'] != ('breaking' if code else 'no rule change') or version['undecided']:
            raise ValueError(f'{name} version comparison changed')
        print(name, observed, version['verdict'])


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        compare(Path(sys.argv[1]).resolve(strict=True), Path(tmp))
