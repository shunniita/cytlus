"""Select the Cytlus compiler from Cargo's JSON build messages."""
import json
from pathlib import Path


def cytlusc_executable(build_output):
    messages = (json.loads(line) for line in build_output.splitlines() if line.strip())
    binaries = [
        Path(message['executable']) for message in messages
        if message['reason'] == 'compiler-artifact' and message['target']['name'] == 'cytlusc'
        and 'bin' in message['target']['kind'] and message.get('executable')
    ]
    if len(binaries) != 1:
        raise ValueError(f'expected one cytlusc executable from Cargo, found {len(binaries)}')
    return binaries[0]
