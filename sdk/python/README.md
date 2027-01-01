# StillkCode Python client

Minimal client for experiments, runs, parameters, and metrics against the local StillkCode server.

```python
import sys
sys.path.append("sdk/python")
from stillk import Stillk

client = Stillk()
print(client.experiments())
print(client.runs())

experiment = client.experiment("baseline")
run = client.start_run(experiment["id"], "run-a")
client.log_params(run["id"], {"lr": "0.1"})
client.log_metric(run["id"], "accuracy", 0.96, 1)
client.log_artifact(run["id"], "model.json", "artifacts/model.json", "model")
print(client.get_run(run["id"]))
client.finish(run["id"], notes="baseline")
```

From this directory:

```bash
python -m unittest discover -s . -p "test_*.py"
```
