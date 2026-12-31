# StillkCode Python client

Minimal client for experiments, runs, parameters, and metrics against the local StillkCode server.

```python
import sys
sys.path.append("sdk/python")
from stillk import Stillk

client = Stillk()
print(client.experiments())
print(client.runs())
```

From this directory:

```bash
python -m unittest discover -s . -p "test_*.py"
```
