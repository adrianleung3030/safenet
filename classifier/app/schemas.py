"""
Pydantic v2 schemas for the SafeNet classifier API.

These mirror the Rust shared-types definitions.  The JSON shapes must match
exactly; the Rust agent deserialises responses using serde_json.
"""

from __future__ import annotations

from datetime import datetime, timezone
from enum import Enum
from typing import Optional

from pydantic import BaseModel, Field


# ── Enumerations ──────────────────────────────────────────────────────────────

class ContentCategory(str, Enum):
    adult         = "adult"
    self_harm     = "self_harm"
    cyberbullying = "cyberbullying"
    violence      = "violence"
    gambling      = "gambling"
    social        = "social"
    gaming        = "gaming"
    streaming     = "streaming"
    education     = "education"
    news          = "news"
    shopping      = "shopping"
    unknown       = "unknown"


class AlertSeverity(str, Enum):
    low      = "low"
    medium   = "medium"
    high     = "high"
    critical = "critical"


class ClassificationTarget(str, Enum):
    url          = "url"
    content      = "content"
    search_query = "search_query"
    ai_prompt    = "ai_prompt"
    image        = "image"


# ── Classification ────────────────────────────────────────────────────────────

class ClassifyRequest(BaseModel):
    request_id: str
    student_id: str
    target:     ClassificationTarget
    content:    str
    hostname:   Optional[str] = None


class CategoryScore(BaseModel):
    category: ContentCategory
    score:    float


class ClassifyResponse(BaseModel):
    request_id: str
    category:   ContentCategory
    confidence: float
    alert:      bool
    reason:     Optional[str] = None
    scores:     list[CategoryScore] = Field(default_factory=list)


# ── Activity events (inbound from agent) ──────────────────────────────────────

class RuleAction(str, Enum):
    allow   = "allow"
    block   = "block"
    inspect = "inspect"
    flag    = "flag"


class Protocol(str, Enum):
    http  = "http"
    https = "https"
    tcp   = "tcp"


class ActivityEvent(BaseModel):
    id:            str
    student_id:    str
    hostname:      str
    url:           Optional[str] = None
    protocol:      Protocol
    dest_port:     int
    action:        RuleAction
    matched_rule:  Optional[str] = None
    category:      Optional[ContentCategory] = None
    confidence:    Optional[float] = None
    tls_inspected: bool = False
    timestamp:     datetime
    duration_ms:   Optional[int] = None


class ActivityBatch(BaseModel):
    agent_version: str
    platform:      str
    events:        list[ActivityEvent]


# ── Alerts ────────────────────────────────────────────────────────────────────

class Alert(BaseModel):
    id:          str
    student_id:  str
    severity:    AlertSeverity
    category:    ContentCategory
    hostname:    str
    url:         Optional[str] = None
    reason:      str
    confidence:  float
    reviewed:    bool = False
    reviewed_by: Optional[str] = None
    timestamp:   datetime


class AlertUpdate(BaseModel):
    reviewed:    bool
    reviewed_by: Optional[str] = None


# ── Policies (served to agent) ────────────────────────────────────────────────

class FilterRuleAction(str, Enum):
    allow   = "allow"
    block   = "block"
    inspect = "inspect"
    flag    = "flag"


class FilterRule(BaseModel):
    id:         int
    name:       str
    category:   ContentCategory
    domains:    list[str]
    action:     FilterRuleAction
    enabled:    bool = True
    updated_at: datetime


class PolicySync(BaseModel):
    rules:     list[FilterRule]
    synced_at: datetime


class FilterRuleCreate(BaseModel):
    name:     str
    category: ContentCategory
    domains:  list[str]
    action:   FilterRuleAction = FilterRuleAction.block
    enabled:  bool = True


class FilterRuleUpdate(BaseModel):
    name:     Optional[str] = None
    category: Optional[ContentCategory] = None
    domains:  Optional[list[str]] = None
    action:   Optional[FilterRuleAction] = None
    enabled:  Optional[bool] = None


# ── Summary stats ─────────────────────────────────────────────────────────────

class DomainCount(BaseModel):
    hostname: str
    count:    int


class ActivitySummary(BaseModel):
    total:       int
    allowed:     int
    blocked:     int
    flagged:     int
    inspected:   int
    top_blocked: list[DomainCount]
