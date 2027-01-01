"""Treino de baseline para o workspace de exemplo do StillkCode."""

from __future__ import annotations

import csv
import json
import math
import os
import random
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent
DATA = ROOT / "data" / "iris.csv"
ARTIFACT = ROOT / "artifacts" / "model.json"
FEATURES = ["sepal_length", "sepal_width", "petal_length", "petal_width"]
TARGET = "species"
BASE = os.environ.get("STILLK_URL", "http://127.0.0.1:7420")


def load_stillk():
    try:
        from stillk import Stillk
        return Stillk
    except ImportError:
        pass
    candidates = []
    env_sdk = os.environ.get("STILLK_SDK")
    if env_sdk:
        candidates.append(Path(env_sdk))
    if len(ROOT.parents) > 1:
        candidates.append(ROOT.parents[1] / "sdk" / "python")
    candidates.append(ROOT / "sdk" / "python")
    for candidate in candidates:
        if (candidate / "stillk" / "client.py").is_file():
            sys.path.insert(0, str(candidate))
            try:
                from stillk import Stillk
                return Stillk
            except ImportError:
                continue
    return None


def post(path: str, payload: dict) -> dict:
    request = urllib.request.Request(
        BASE + path,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.loads(response.read().decode("utf-8"))


def load_rows() -> list[dict[str, str]]:
    with DATA.open(newline="", encoding="utf-8") as handle:
        return list(csv.DictReader(handle))


def to_float(value: str | None) -> float | None:
    if value is None:
        return None
    text = value.strip()
    if not text or text.lower() in {"na", "nan", "null"}:
        return None
    try:
        return float(text)
    except ValueError:
        return None


def clean(rows: list[dict[str, str]]) -> list[dict[str, str]]:
    cleaned = []
    for row in rows:
        item = dict(row)
        missing = False
        for feature in FEATURES:
            number = to_float(item.get(feature))
            if number is None:
                missing = True
                break
            item[feature] = str(number)
        if not missing and item.get(TARGET):
            cleaned.append(item)
    return cleaned


def split(rows: list[dict[str, str]], ratio: float = 0.8) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    shuffled = rows[:]
    random.Random(7).shuffle(shuffled)
    cut = int(len(shuffled) * ratio)
    return shuffled[:cut], shuffled[cut:]


def standardize(rows: list[dict[str, str]]) -> tuple[list[float], list[float]]:
    means = []
    stds = []
    for feature in FEATURES:
        values = [float(row[feature]) for row in rows]
        mean = sum(values) / len(values)
        var = sum((value - mean) ** 2 for value in values) / len(values)
        means.append(mean)
        stds.append(math.sqrt(var) or 1.0)
    return means, stds


def vector(row: dict[str, str], means: list[float], stds: list[float]) -> list[float]:
    return [(float(row[feature]) - means[i]) / stds[i] for i, feature in enumerate(FEATURES)]


def softmax(scores: list[float]) -> list[float]:
    peak = max(scores)
    exps = [math.exp(score - peak) for score in scores]
    total = sum(exps)
    return [value / total for value in exps]


def train(rows: list[dict[str, str]], epochs: int = 40, lr: float = 0.15):
    classes = sorted({row[TARGET] for row in rows})
    means, stds = standardize(rows)
    weights = [[0.0 for _ in FEATURES] for _ in classes]
    bias = [0.0 for _ in classes]
    history = []
    for epoch in range(epochs):
        loss = 0.0
        correct = 0
        random.Random(epoch).shuffle(rows)
        for row in rows:
            x = vector(row, means, stds)
            scores = [
                bias[k] + sum(weights[k][j] * x[j] for j in range(len(FEATURES)))
                for k in range(len(classes))
            ]
            probs = softmax(scores)
            label = classes.index(row[TARGET])
            loss += -math.log(max(probs[label], 1e-9))
            if max(range(len(classes)), key=lambda k: probs[k]) == label:
                correct += 1
            for k in range(len(classes)):
                error = probs[k] - (1.0 if k == label else 0.0)
                bias[k] -= lr * error
                for j in range(len(FEATURES)):
                    weights[k][j] -= lr * error * x[j]
        history.append(
            {
                "step": epoch,
                "loss": loss / len(rows),
                "accuracy": correct / len(rows),
            }
        )
    model = {
        "kind": "softmax",
        "features": FEATURES,
        "classes": classes,
        "weights": weights,
        "bias": bias,
        "means": means,
        "stds": stds,
    }
    return model, history


def evaluate(model: dict, rows: list[dict[str, str]]) -> float:
    correct = 0
    for row in rows:
        x = vector(row, model["means"], model["stds"])
        scores = [
            model["bias"][k] + sum(model["weights"][k][j] * x[j] for j in range(len(FEATURES)))
            for k in range(len(model["classes"]))
        ]
        pred = model["classes"][max(range(len(scores)), key=lambda k: scores[k])]
        if pred == row[TARGET]:
            correct += 1
    return correct / max(len(rows), 1)


def main() -> None:
    rows = clean(load_rows())
    train_rows, test_rows = split(rows)
    model, history = train(train_rows)
    accuracy = evaluate(model, test_rows)
    ARTIFACT.parent.mkdir(exist_ok=True)
    ARTIFACT.write_text(json.dumps(model, indent=2), encoding="utf-8")

    try:
        Stillk = load_stillk()
        if Stillk is not None:
            client = Stillk(BASE)
            experiment = client.experiment("iris-live")
            run = client.start_run(experiment["id"], "softmax-live")
            client.log_params(run["id"], {"lr": "0.15", "epochs": "40", "features": ",".join(FEATURES)})
            for point in history:
                client.log_metric(run["id"], "loss", point["loss"], point["step"])
                client.log_metric(run["id"], "accuracy", point["accuracy"], point["step"])
            client.log_artifact(run["id"], "model.json", "artifacts/model.json", "model")
            client.finish(run["id"], notes=f"test_accuracy={accuracy:.3f}")
            models = client.models()
            model_id = next((item["id"] for item in models if item["name"] == "iris-logreg"), None)
            if model_id is None:
                model_id = client.model("iris-logreg", "classification")["id"]
            client.register_version(
                model_id,
                "artifacts/model.json",
                {"accuracy": accuracy, "loss": history[-1]["loss"]},
                run_id=run["id"],
                notes="treino ao vivo",
            )
        else:
            experiment = post("/api/experiments", {"name": "iris-live"})
            run = post("/api/runs", {"experiment_id": experiment["id"], "name": "softmax-live"})
            post(f"/api/runs/{run['id']}/params", {"lr": "0.15", "epochs": "40", "features": ",".join(FEATURES)})
            for point in history:
                post(f"/api/runs/{run['id']}/metrics", {"key": "loss", "value": point["loss"], "step": point["step"]})
                post(
                    f"/api/runs/{run['id']}/metrics",
                    {"key": "accuracy", "value": point["accuracy"], "step": point["step"]},
                )
            post(
                f"/api/runs/{run['id']}/artifacts",
                {"name": "model.json", "path": "artifacts/model.json", "kind": "model"},
            )
            post(f"/api/runs/{run['id']}/finish", {"status": "completed", "notes": f"test_accuracy={accuracy:.3f}"})
            models = json.loads(urllib.request.urlopen(BASE + "/api/models", timeout=10).read().decode("utf-8"))
            model_id = next((item["id"] for item in models if item["name"] == "iris-logreg"), None)
            if model_id is None:
                created = post("/api/models", {"name": "iris-logreg", "task": "classification"})
                model_id = created["id"]
            post(
                f"/api/models/{model_id}/versions",
                {
                    "run_id": run["id"],
                    "artifact_path": "artifacts/model.json",
                    "metrics": {"accuracy": accuracy, "loss": history[-1]["loss"]},
                    "notes": "treino ao vivo",
                },
            )
    except (urllib.error.URLError, TimeoutError, KeyError, RuntimeError) as err:
        print(f"tracking local apenas: {err}")

    print(f"treino={len(train_rows)} teste={len(test_rows)} accuracy={accuracy:.3f}")
    print(f"artefato={ARTIFACT}")


if __name__ == "__main__":
    main()
