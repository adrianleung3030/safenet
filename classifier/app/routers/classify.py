"""
Classification endpoint.

POST /api/v1/classify: called by the Rust agent for every inspected connection.
"""

import asyncio
import json
import logging
from datetime import datetime, timezone

from fastapi import APIRouter, Depends
from sqlalchemy.ext.asyncio import AsyncSession

from app.database import get_db
from app.ml.classifier import classify
from app.models import AlertRecord
from app.schemas import (
    AlertSeverity,
    ClassificationTarget,
    ClassifyRequest,
    ClassifyResponse,
    ContentCategory,
)

logger    = logging.getLogger(__name__)
router    = APIRouter(prefix="/api/v1", tags=["Classification"])

# SSE broadcast queue; alert_processor.py reads from here.
_alert_queue: asyncio.Queue[dict] = asyncio.Queue(maxsize=1000)


def get_alert_queue() -> asyncio.Queue[dict]:
    return _alert_queue


@router.post("/classify", response_model=ClassifyResponse)
async def classify_content(
    body: ClassifyRequest,
    db:   AsyncSession = Depends(get_db),
) -> ClassifyResponse:
    """
    Classify a URL, text fragment, search query, AI prompt, or image.

    Called by the Rust agent for every connection in the Inspect path.
    Latency target: < 50 ms for URL and text targets (excluding image).

    Args:
        body: Classification request from the agent.
        db:   Database session (injected).

    Returns:
        Classification result including category, confidence, and alert flag.
    """
    logger.debug(
        "Classify request: student=%s target=%s content_len=%d",
        body.student_id, body.target, len(body.content),
    )

    result = classify(
        target=body.target,
        content=body.content,
        hostname=body.hostname,
    )

    # Persist alert if triggered.
    if result.alert:
        await _persist_alert(db, body, result)

    logger.info(
        "Classified: student=%s category=%s confidence=%.2f alert=%s",
        body.student_id, result.category, result.confidence, result.alert,
    )

    return ClassifyResponse(
        request_id=body.request_id,
        category=result.category,
        confidence=result.confidence,
        alert=result.alert,
        reason=result.reason,
        scores=result.scores,
    )


async def _persist_alert(db: AsyncSession, req: ClassifyRequest, result) -> None:
    """Save an alert to the database and broadcast to SSE clients."""
    import uuid

    severity = _severity_for(result.category, result.confidence)
    alert_id = str(uuid.uuid4())

    record = AlertRecord(
        alert_id=alert_id,
        student_id=req.student_id,
        severity=severity.value,
        category=result.category.value,
        hostname=req.hostname or "unknown",
        url=req.content if req.target == ClassificationTarget.url else None,
        reason=result.reason or "",
        confidence=result.confidence,
        reviewed=False,
        timestamp=datetime.now(timezone.utc),
    )
    db.add(record)
    await db.commit()

    # Broadcast to SSE stream (non-blocking).
    payload = {
        "id":          alert_id,
        "student_id":  req.student_id,
        "severity":    severity.value,
        "category":    result.category.value,
        "hostname":    req.hostname or "unknown",
        "reason":      result.reason,
        "confidence":  result.confidence,
        "timestamp":   datetime.now(timezone.utc).isoformat(),
    }
    try:
        _alert_queue.put_nowait(payload)
    except asyncio.QueueFull:
        logger.warning("Alert SSE queue full, dropping broadcast")


def _severity_for(category: ContentCategory, confidence: float) -> AlertSeverity:
    """Determine alert severity from category and confidence."""
    if category == ContentCategory.self_harm:
        return AlertSeverity.critical if confidence >= 0.85 else AlertSeverity.high
    if category in (ContentCategory.cyberbullying, ContentCategory.violence):
        return AlertSeverity.high if confidence >= 0.80 else AlertSeverity.medium
    return AlertSeverity.medium if confidence >= 0.75 else AlertSeverity.low
