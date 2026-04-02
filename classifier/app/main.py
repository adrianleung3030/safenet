"""
SafeNet Classifier API: FastAPI application entrypoint.

Services
--------
POST /api/v1/classify          AI content classification (called by Rust agent)
POST /api/v1/events            Activity event ingestion (called by Rust agent)
GET  /api/v1/events/stream     SSE alert stream (consumed by React dashboard)
GET  /api/v1/events/summary    Aggregate stats (dashboard summary panel)
GET  /api/v1/policies          Filter rule CRUD (dashboard policy editor)
GET  /api/v1/policies/sync     Rule set for agent cache sync
GET  /api/v1/alerts            Alert management (dashboard alerts panel)
GET  /health                   Liveness probe

Running
-------
.. code-block:: bash

    cd classifier
    pip install -e ".[dev]"
    uvicorn app.main:app --reload --port 8001

OpenAPI docs at http://localhost:8001/docs
"""

import logging
from contextlib import asynccontextmanager

from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware

from app.database import create_tables
from app.routers import alerts, classify, events, policies
from app.seeds import seed_defaults

logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s  %(levelname)-8s  %(name)s  %(message)s",
)


@asynccontextmanager
async def lifespan(app: FastAPI):
    await create_tables()
    await seed_defaults()
    logging.getLogger(__name__).info("SafeNet Classifier API ready")
    yield


app = FastAPI(
    title="SafeNet Classifier API",
    description=(
        "AI classification and event management API for the SafeNet "
        "student online safety platform.\n\n"
        "The Rust on-device agent calls `/classify` and `/events`. "
        "The React dashboard consumes `/alerts`, `/policies`, and the SSE stream."
    ),
    version="0.1.0",
    lifespan=lifespan,
)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["http://localhost:5173", "http://localhost:3000"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

app.include_router(classify.router)
app.include_router(events.router)
app.include_router(policies.router)
app.include_router(alerts.router)


@app.get("/health", tags=["Health"])
async def health() -> dict:
    """Liveness probe for load balancers and container orchestration."""
    return {"status": "ok", "service": "safenet-classifier"}
