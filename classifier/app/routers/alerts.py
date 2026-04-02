"""
Alert management endpoints.

GET    /api/v1/alerts           Paginated alert list (newest first)
GET    /api/v1/alerts/{id}      Single alert
PATCH  /api/v1/alerts/{id}      Mark reviewed / assign reviewer
DELETE /api/v1/alerts/{id}      Dismiss an alert
"""

import logging
from datetime import datetime, timezone

from fastapi import APIRouter, Depends, HTTPException, Query, status
from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from app.database import get_db
from app.models import AlertRecord
from app.schemas import Alert, AlertSeverity, AlertUpdate, ContentCategory

logger = logging.getLogger(__name__)
router = APIRouter(prefix="/api/v1/alerts", tags=["Alerts"])


def _orm_to_schema(row: AlertRecord) -> Alert:
    return Alert(
        id=          row.alert_id,
        student_id=  row.student_id,
        severity=    AlertSeverity(row.severity),
        category=    ContentCategory(row.category),
        hostname=    row.hostname,
        url=         row.url,
        reason=      row.reason,
        confidence=  row.confidence,
        reviewed=    row.reviewed,
        reviewed_by= row.reviewed_by,
        timestamp=   row.timestamp,
    )


async def _get_or_404(alert_id: str, db: AsyncSession) -> AlertRecord:
    q   = select(AlertRecord).where(AlertRecord.alert_id == alert_id)
    row = (await db.execute(q)).scalar_one_or_none()
    if row is None:
        raise HTTPException(status_code=404, detail=f"Alert {alert_id} not found")
    return row


@router.get("", response_model=list[Alert])
async def list_alerts(
    student_id: str | None   = Query(default=None),
    severity:   str | None   = Query(default=None),
    reviewed:   bool | None  = Query(default=None),
    limit:      int          = Query(default=50, ge=1, le=200),
    offset:     int          = Query(default=0,  ge=0),
    db: AsyncSession = Depends(get_db),
) -> list[Alert]:
    """
    Return paginated alerts, newest first.

    Args:
        student_id: Filter to one student.
        severity:   Filter by severity level (low / medium / high / critical).
        reviewed:   Filter by review status.
        limit:      Max records per page (default 50).
        offset:     Pagination offset.
    """
    q = select(AlertRecord).order_by(AlertRecord.timestamp.desc()).limit(limit).offset(offset)
    if student_id: q = q.where(AlertRecord.student_id == student_id)
    if severity:   q = q.where(AlertRecord.severity   == severity)
    if reviewed is not None: q = q.where(AlertRecord.reviewed == reviewed)
    rows = (await db.execute(q)).scalars().all()
    return [_orm_to_schema(r) for r in rows]


@router.get("/{alert_id}", response_model=Alert)
async def get_alert(alert_id: str, db: AsyncSession = Depends(get_db)) -> Alert:
    return _orm_to_schema(await _get_or_404(alert_id, db))


@router.patch("/{alert_id}", response_model=Alert)
async def update_alert(
    alert_id: str,
    body:     AlertUpdate,
    db:       AsyncSession = Depends(get_db),
) -> Alert:
    """Mark an alert as reviewed (or un-reviewed) and record the reviewer."""
    row = await _get_or_404(alert_id, db)
    row.reviewed    = body.reviewed
    row.reviewed_by = body.reviewed_by
    await db.commit()
    await db.refresh(row)
    logger.info("Alert %s marked reviewed=%s by %s", alert_id, body.reviewed, body.reviewed_by)
    return _orm_to_schema(row)


@router.delete("/{alert_id}", status_code=status.HTTP_204_NO_CONTENT)
async def dismiss_alert(alert_id: str, db: AsyncSession = Depends(get_db)) -> None:
    """Dismiss (delete) an alert."""
    row = await _get_or_404(alert_id, db)
    await db.delete(row)
    await db.commit()
    logger.info("Alert %s dismissed", alert_id)
