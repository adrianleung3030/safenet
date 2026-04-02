"""Seed default filter rules on first startup."""

import logging
from datetime import datetime, timezone

from sqlalchemy import select
from app.database import AsyncSessionLocal
from app.models import FilterRule

logger = logging.getLogger(__name__)

_DEFAULTS = [
    dict(name="Block adult content",     category="adult",         domains="pornhub.com,xvideos.com,xhamster.com",                   action="block",   enabled=True),
    dict(name="Inspect social media",    category="social",        domains="tiktok.com,instagram.com,snapchat.com,facebook.com",      action="inspect", enabled=True),
    dict(name="Flag gaming sites",       category="gaming",        domains="roblox.com,miniclip.com,coolmathgames.com",               action="flag",    enabled=True),
    dict(name="Allow education",         category="education",     domains="khanacademy.org,education.gov.au,britannica.com",         action="allow",   enabled=True),
    dict(name="Block gambling",          category="gambling",      domains="bet365.com,pokerstars.com,ladbrokes.com",                 action="block",   enabled=True),
    dict(name="Inspect AI prompts",      category="unknown",       domains="chat.openai.com,gemini.google.com,claude.ai",             action="inspect", enabled=True),
]


async def seed_defaults() -> None:
    async with AsyncSessionLocal() as db:
        existing = (await db.execute(select(FilterRule))).scalars().first()
        if existing:
            return
        for d in _DEFAULTS:
            db.add(FilterRule(**d, updated_at=datetime.now(timezone.utc)))
        await db.commit()
        logger.info("Seeded %d default filter rules", len(_DEFAULTS))
