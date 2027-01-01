"""Cliente mínimo para registrar experimentos no StillkCode."""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request


class Stillk:
    def __init__(self, base: str = "http://127.0.0.1:7420") -> None:
        self.base = base.rstrip("/")

    def _request(self, method: str, path: str, payload: dict | None = None):
        data = None if payload is None else json.dumps(payload).encode("utf-8")
        request = urllib.request.Request(
            self.base + path,
            data=data,
            headers={"Content-Type": "application/json"},
            method=method,
        )
        try:
            with urllib.request.urlopen(request, timeout=15) as response:
                raw = response.read().decode("utf-8")
        except urllib.error.HTTPError as err:
            body = err.read().decode("utf-8", errors="replace")
            try:
                parsed = json.loads(body)
                message = parsed.get("error") or body
            except json.JSONDecodeError:
                message = body or str(err)
            raise RuntimeError(message) from err
        except urllib.error.URLError as err:
            raise RuntimeError(str(err.reason) if err.reason else str(err)) from err
        try:
            return json.loads(raw)
        except json.JSONDecodeError as err:
            raise RuntimeError("resposta inválida do servidor") from err

    def _post(self, path: str, payload: dict) -> dict:
        return self._request("POST", path, payload)

    def _run_path(self, run_id: str, suffix: str) -> str:
        encoded = urllib.parse.quote(run_id, safe="")
        return f"/api/runs/{encoded}/{suffix}"

    def experiments(self) -> list:
        return self._request("GET", "/api/experiments")

    def runs(self, experiment_id: str | None = None) -> list:
        path = "/api/runs"
        if experiment_id:
            query = urllib.parse.urlencode({"experiment_id": experiment_id})
            path = f"{path}?{query}"
        return self._request("GET", path)

    def experiment(self, name: str) -> dict:
        return self._post("/api/experiments", {"name": name})

    def start_run(self, experiment_id: str, name: str) -> dict:
        return self._post("/api/runs", {"experiment_id": experiment_id, "name": name})

    def get_run(self, run_id: str) -> dict:
        encoded = urllib.parse.quote(run_id, safe="")
        return self._request("GET", f"/api/runs/{encoded}")

    def log_params(self, run_id: str, params: dict) -> dict:
        return self._post(self._run_path(run_id, "params"), params)

    def log_metric(self, run_id: str, key: str, value: float, step: int = 0) -> dict:
        return self._post(self._run_path(run_id, "metrics"), {"key": key, "value": value, "step": step})

    def log_artifact(self, run_id: str, name: str, path: str, kind: str = "file") -> dict:
        return self._post(
            self._run_path(run_id, "artifacts"),
            {"name": name, "path": path, "kind": kind},
        )

    def finish(self, run_id: str, status: str = "completed", notes: str | None = None) -> dict:
        payload: dict = {"status": status}
        if notes is not None:
            payload["notes"] = notes
        return self._post(self._run_path(run_id, "finish"), payload)

    def models(self) -> list:
        return self._request("GET", "/api/models")

    def model(self, name: str, task: str) -> dict:
        return self._post("/api/models", {"name": name, "task": task})

    def get_model(self, model_id: str) -> dict:
        encoded = urllib.parse.quote(model_id, safe="")
        return self._request("GET", f"/api/models/{encoded}")

    def register_version(
        self,
        model_id: str,
        artifact_path: str,
        metrics: dict | None = None,
        run_id: str | None = None,
        notes: str | None = None,
    ) -> dict:
        encoded = urllib.parse.quote(model_id, safe="")
        payload: dict = {"artifact_path": artifact_path, "metrics": metrics or {}}
        if run_id is not None:
            payload["run_id"] = run_id
        if notes is not None:
            payload["notes"] = notes
        return self._post(f"/api/models/{encoded}/versions", payload)

    def model_history(self, model_id: str) -> list:
        encoded = urllib.parse.quote(model_id, safe="")
        return self._request("GET", f"/api/models/{encoded}/history")

    def set_stage(self, model_id: str, version: int, stage: str) -> dict:
        encoded = urllib.parse.quote(model_id, safe="")
        return self._post(f"/api/models/{encoded}/versions/{int(version)}/stage", {"stage": stage})
