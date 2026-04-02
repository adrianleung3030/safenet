"""
Filter policy management endpoints.

Full CRUD for FilterRule records, plus the /sync endpoint the Rust agent
polls every 60 seconds to get the current rule set.

Endpoints
---------
GET    /api/v1/policies        List all rules (optionally by category)
POST   /api/v1/policies        Create a rule
GET    /api/v1/policies/{id}   Get one rule
PATCH  /api/v1/policies/{id}   Partially update a rule
DELETE /api/v1/policies/{id}   Delete a rule
GET    /api/v1/policies/sync   Full rule set for agent cache (Rust polls this)
"""

import logging
from datetime import datetime, timezone

from fastapi import APIRouter, Depends, HTTPException, Query, status
from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from app.database import get_db
from app.models import FilterRule as FilterRuleORM
from app.schemas import (
    FilterRule,
    FilterRuleCreate,
    FilterRuleUpdate,
    PolicySync,
)

logger = logging.getLogger(__name__)
router = APIRouter(prefix="/api/v1/policies", tags=["Policies"])


# ── Helpers ───────────────────────────────────────────────────────────────────

async def _get_or_404(rule_id: int, db: AsyncSession) -> FilterRuleORM:
    row = await db.get(FilterRuleORM, rule_id)
    if row is None:
        raise HTTPException(status_code=404, detail=f"Rule {rule_id} not found")
    return row


def _orm_to_schema(row: FilterRuleORM) -> FilterRule:
    return FilterRule(
        id=row.id,
        name=row.name,
        category=row.category,
        domains=row.domains_list(),
        action=row.action,
        enabled=row.enabled,
        updated_at=row.updated_at,
    )


# ── Endpoints ─────────────────────────────────────────────────────────────────

@router.get("", response_model=list[FilterRule])
async def list_rules(
    category: str | None = Query(default=None, description="Filter by content category"),
    db: AsyncSession = Depends(get_db),
) -> list[FilterRule]:
    """List all filter rules, optionally filtered by category."""
    q = select(FilterRuleORM).order_by(FilterRuleORM.id)
    if category:
        q = q.where(FilterRuleORM.category == category)
    rows = (await db.execute(q)).scalars().all()
    return [_orm_to_schema(r) for r in rows]


@router.post("", response_model=FilterRule, status_code=status.HTTP_201_CREATED)
async def create_rule(
    body: FilterRuleCreate,
    db:   AsyncSession = Depends(get_db),
) -> FilterRule:
    """Create a new filter rule."""
    row = FilterRuleORM(
        name=body.name,
        category=body.category.value,
        domains=",".join(body.domains),
        action=body.action.value,
        enabled=body.enabled,
        updated_at=datetime.now(timezone.utc),
    )
    db.add(row)
    await db.commit()
    await db.refresh(row)
    logger.info("Created rule id=%d name=%r", row.id, row.name)
    return _orm_to_schema(row)


@router.get("/sync", response_model=PolicySync)
async def sync_rules(db: AsyncSession = Depends(get_db)) -> PolicySync:
    """
    Return the complete enabled rule set for agent cache synchronisation.

    The Rust agent polls this endpoint every ``SAFENET_POLICY_SYNC_SECS``
    seconds and atomically replaces its DashMap cache with the response.
    Only enabled rules are included; disabled rules are filtered here to
    keep the agent's evaluation path simple.
    """
    q    = select(FilterRuleORM).where(FilterRuleORM.enabled == True)
    rows = (await db.execute(q)).scalars().all()
    return PolicySync(
        rules=[_orm_to_schema(r) for r in rows],
        synced_at=datetime.now(timezone.utc),
    )


@router.get("/{rule_id}", response_model=FilterRule)
async def get_rule(rule_id: int, db: AsyncSession = Depends(get_db)) -> FilterRule:
    """Retrieve a single filter rule by ID."""
    return _orm_to_schema(await _get_or_404(rule_id, db))


@router.patch("/{rule_id}", response_model=FilterRule)
async def update_rule(
    rule_id: int,
    body:    FilterRuleUpdate,
    db:      AsyncSession = Depends(get_db),
) -> FilterRule:
    """Partially update a filter rule. Only supplied fields are modified."""
    row = await _get_or_404(rule_id, db)
    if body.name     is not None: row.name     = body.name
    if body.category is not None: row.category = body.category.value
    if body.domains  is not None: row.domains  = ",".join(body.domains)
    if body.action   is not None: row.action   = body.action.value
    if body.enabled  is not None: row.enabled  = body.enabled
    row.updated_at = datetime.now(timezone.utc)
    await db.commit()
    await db.refresh(row)
    logger.info("Updated rule id=%d", row.id)
    return _orm_to_schema(row)


@router.delete("/{rule_id}", status_code=status.HTTP_204_NO_CONTENT)
async def delete_rule(rule_id: int, db: AsyncSession = Depends(get_db)) -> None:
    """Delete a filter rule."""
    row = await _get_or_404(rule_id, db)
    await db.delete(row)
    await db.commit()
    logger.info("Deleted rule id=%d", rule_id)
