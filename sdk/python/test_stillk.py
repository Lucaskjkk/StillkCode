"""Unit tests for the StillkCode Python tracking client."""

from __future__ import annotations

import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

from stillk import Stillk


class MockStillkHandler(BaseHTTPRequestHandler):
    requests: list[tuple[str, str, dict | None]] = []

    def log_message(self, format: str, *args) -> None:  # noqa: A003
        return

    def _read_json(self) -> dict | None:
        length = int(self.headers.get("Content-Length", "0") or 0)
        if length == 0:
            return None
        return json.loads(self.rfile.read(length).decode("utf-8"))

    def _send(self, status: int, payload) -> None:
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        MockStillkHandler.requests.append(("GET", self.path, None))
        if parsed.path == "/api/experiments":
            self._send(200, [{"id": "exp-1", "name": "baseline"}])
            return
        if parsed.path == "/api/runs":
            experiment_id = parse_qs(parsed.query).get("experiment_id", [None])[0]
            runs = [{"id": "run-1", "experiment_id": "exp-1", "name": "run-a"}]
            if experiment_id and experiment_id != "exp-1":
                runs = []
            self._send(200, runs)
            return
        if parsed.path == "/api/runs/run-1":
            self._send(200, {"id": "run-1", "name": "run-a", "status": "running"})
            return
        if parsed.path == "/api/models":
            self._send(200, [{"id": "model-1", "name": "iris-logreg", "task": "classification"}])
            return
        if parsed.path == "/api/models/model-1":
            self._send(200, {"id": "model-1", "name": "iris-logreg", "versions": []})
            return
        if parsed.path == "/api/models/model-1/history":
            self._send(
                200,
                [{"id": "evt-1", "action": "create", "detail": "modelo registrado", "created_at": "2027-01-01T12:00:00Z"}],
            )
            return
        self._send(404, {"error": "run não encontrado"})

    def do_POST(self) -> None:  # noqa: N802
        payload = self._read_json()
        MockStillkHandler.requests.append(("POST", self.path, payload))
        if self.path == "/api/experiments":
            self._send(200, {"id": "exp-1", "name": payload["name"]})
            return
        if self.path == "/api/runs":
            self._send(200, {"id": "run-1", **payload})
            return
        if self.path == "/api/runs/run-1/params":
            self._send(200, {"ok": True})
            return
        if self.path == "/api/runs/run-1/metrics":
            self._send(200, {"ok": True})
            return
        if self.path == "/api/runs/run-1/artifacts":
            self._send(200, {"id": "art-1", **payload})
            return
        if self.path == "/api/models":
            self._send(200, {"id": "model-1", "name": payload["name"], "task": payload["task"]})
            return
        if self.path == "/api/models/model-1/versions":
            self._send(200, {"id": "ver-1", "model_id": "model-1", **payload})
            return
        if self.path == "/api/models/model-1/versions/1/stage":
            stage = (payload or {}).get("stage")
            if stage not in {"staging", "production", "archived"}:
                self._send(400, {"error": "estágio inválido"})
                return
            self._send(
                200,
                {
                    "id": "model-1",
                    "name": "iris-logreg",
                    "versions": [{"version": 1, "stage": stage}],
                },
            )
            return
        if self.path == "/api/runs/run-1/finish":
            self._send(
                200,
                {
                    "id": "run-1",
                    "status": payload.get("status", "completed"),
                    "notes": payload.get("notes"),
                },
            )
            return
        if self.path == "/api/runs/missing/finish":
            self._send(404, {"error": "run não encontrado"})
            return
        self._send(400, {"error": "rota desconhecida"})


class StillkClientTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), MockStillkHandler)
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()
        host, port = cls.server.server_address
        cls.client = Stillk(f"http://{host}:{port}")

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.server.server_close()

    def setUp(self) -> None:
        MockStillkHandler.requests = []

    def test_lists_experiments_and_runs(self) -> None:
        experiments = self.client.experiments()
        runs = self.client.runs()
        filtered = self.client.runs("exp-1")
        encoded = self.client.runs("exp 1/a")
        self.assertEqual(experiments[0]["name"], "baseline")
        self.assertEqual(runs[0]["id"], "run-1")
        self.assertEqual(filtered[0]["experiment_id"], "exp-1")
        self.assertEqual(encoded, [])
        paths = [item[1] for item in MockStillkHandler.requests]
        self.assertIn("/api/runs?experiment_id=exp+1%2Fa", paths)

    def test_tracks_a_run(self) -> None:
        experiment = self.client.experiment("baseline")
        run = self.client.start_run(experiment["id"], "run-a")
        self.client.log_params(run["id"], {"lr": "0.1"})
        self.client.log_metric(run["id"], "accuracy", 0.96, 1)
        artifact = self.client.log_artifact(run["id"], "model.json", "artifacts/model.json", "model")
        loaded = self.client.get_run(run["id"])
        finished = self.client.finish(run["id"], notes="baseline")
        self.assertEqual(experiment["id"], "exp-1")
        self.assertEqual(run["name"], "run-a")
        self.assertEqual(artifact["path"], "artifacts/model.json")
        self.assertEqual(loaded["id"], "run-1")
        self.assertEqual(finished["status"], "completed")
        self.assertEqual(finished["notes"], "baseline")

    def test_raises_the_api_error_message(self) -> None:
        with self.assertRaises(RuntimeError) as raised:
            self.client.finish("missing")
        self.assertIn("run não encontrado", str(raised.exception))

    def test_encodes_run_id_path_segments(self) -> None:
        with self.assertRaises(RuntimeError):
            self.client.finish("run 1/a")
        paths = [item[1] for item in MockStillkHandler.requests]
        self.assertIn("/api/runs/run%201%2Fa/finish", paths)

    def test_encodes_get_run_path_segments(self) -> None:
        with self.assertRaises(RuntimeError):
            self.client.get_run("run 1/a")
        paths = [item[1] for item in MockStillkHandler.requests]
        self.assertIn("/api/runs/run%201%2Fa", paths)

    def test_wraps_connection_errors(self) -> None:
        client = Stillk("http://127.0.0.1:1")
        with self.assertRaises(RuntimeError):
            client.experiments()

    def test_registers_a_model_version(self) -> None:
        models = self.client.models()
        created = self.client.model("iris-logreg", "classification")
        loaded = self.client.get_model(created["id"])
        version = self.client.register_version(
            created["id"],
            "artifacts/model.json",
            {"accuracy": 0.96},
            run_id="run-1",
            notes="treino ao vivo",
        )
        history = self.client.model_history(created["id"])
        self.assertEqual(models[0]["name"], "iris-logreg")
        self.assertEqual(created["id"], "model-1")
        self.assertEqual(loaded["name"], "iris-logreg")
        self.assertEqual(version["artifact_path"], "artifacts/model.json")
        self.assertEqual(version["run_id"], "run-1")
        self.assertEqual(history[0]["created_at"], "2027-01-01T12:00:00Z")

    def test_encodes_model_id_path_segments(self) -> None:
        with self.assertRaises(RuntimeError):
            self.client.get_model("model 1/a")
        paths = [item[1] for item in MockStillkHandler.requests]
        self.assertIn("/api/models/model%201%2Fa", paths)

    def test_sets_a_model_stage(self) -> None:
        moved = self.client.set_stage("model-1", 1, "production")
        self.assertEqual(moved["versions"][0]["stage"], "production")
        with self.assertRaises(RuntimeError) as raised:
            self.client.set_stage("model-1", 1, "shadow")
        self.assertIn("estágio inválido", str(raised.exception))
        with self.assertRaises(RuntimeError):
            self.client.set_stage("model 1/a", 1, "staging")
        paths = [item[1] for item in MockStillkHandler.requests]
        self.assertIn("/api/models/model%201%2Fa/versions/1/stage", paths)


if __name__ == "__main__":
    unittest.main()
