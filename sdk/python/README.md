# StillkCode Python client

Minimal client for experiments, runs, parameters, metrics, artifacts, model versions, and stage changes against the local StillkCode server.

This package is meant to be used from the repository (`sys.path` or `STILLK_SDK`). It is not published to PyPI.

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

model = client.model("iris-logreg", "classification")
client.register_version(model["id"], "artifacts/model.json", {"accuracy": 0.96}, run_id=run["id"])
client.set_stage(model["id"], 1, "production")
print(client.model_history(model["id"]))
```

From this directory:

```bash
python -m unittest discover -s . -p "test_*.py"
```
