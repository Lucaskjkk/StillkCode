# Iris classifier

Workspace de exemplo do StillkCode.

- `data/iris.csv` — baseline com alguns nulos e um outlier
- `data/iris-current.csv` — lote de produção com deslocamento para drift
- `train.py` — treino softmax e registro de experimento pelo cliente Python, com fallback HTTP, notas de acurácia no run e notas da versão no registry
- `notebooks/explore.ipynb` — exploração interativa
