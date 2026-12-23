FROM python:3.12-slim

WORKDIR /app

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1

COPY repo/server/requirements.txt ./requirements.txt

RUN pip install --no-cache-dir -r requirements.txt "mem0ai==2.2.1" "google-genai>=1.0.0" "spacy>=3.7.0" \
    && python -m spacy download en_core_web_sm

COPY repo/server/ ./
COPY repo/mem0/memory/main.py /usr/local/lib/python3.12/site-packages/mem0/memory/main.py

EXPOSE 8000

CMD ["sh", "-c", "alembic upgrade head && exec uvicorn main:app --host 0.0.0.0 --port 8000"]
