"""SQLAlchemy ORM models for SafeNet classifier service."""

from datetime import datetime, timezone
from sqlalchemy import Boolean, DateTime, Float, ForeignKey, Integer, String, Text
from sqlalchemy.orm import Mapped, mapped_column, relationship
from app.database import Base


class FilterRule(Base):
    """A URL / domain filter rule managed by the admin dashboard."""

    __tablename__ = "filter_rules"

    id:         Mapped[int]      = mapped_column(Integer, primary_key=True, index=True)
    name:       Mapped[str]      = mapped_column(String(200), nullable=False)
    category:   Mapped[str]      = mapped_column(String(50),  nullable=False)
    domains:    Mapped[str]      = mapped_column(Text,         nullable=False)  # comma-separated
    action:     Mapped[str]      = mapped_column(String(10),   nullable=False, default="block")
    enabled:    Mapped[bool]     = mapped_column(Boolean,      nullable=False, default=True)
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        default=lambda: datetime.now(timezone.utc),
        onupdate=lambda: datetime.now(timezone.utc),
    )

    def domains_list(self) -> list[str]:
        return [d.strip() for d in self.domains.split(",") if d.strip()]


class ActivityLog(Base):
    """A network activity event received from the agent."""

    __tablename__ = "activity_logs"

    id:            Mapped[int]          = mapped_column(Integer, primary_key=True, index=True)
    event_id:      Mapped[str]          = mapped_column(String(36), unique=True, index=True)
    student_id:    Mapped[str]          = mapped_column(String(100), index=True)
    hostname:      Mapped[str]          = mapped_column(String(255))
    url:           Mapped[str | None]   = mapped_column(Text, nullable=True)
    protocol:      Mapped[str]          = mapped_column(String(10))
    dest_port:     Mapped[int]          = mapped_column(Integer)
    action:        Mapped[str]          = mapped_column(String(10))
    matched_rule:  Mapped[str | None]   = mapped_column(String(200), nullable=True)
    category:      Mapped[str | None]   = mapped_column(String(50),  nullable=True)
    confidence:    Mapped[float | None] = mapped_column(Float,        nullable=True)
    tls_inspected: Mapped[bool]         = mapped_column(Boolean, default=False)
    timestamp:     Mapped[datetime]     = mapped_column(DateTime(timezone=True), index=True)
    duration_ms:   Mapped[int | None]   = mapped_column(Integer, nullable=True)


class AlertRecord(Base):
    """An alert generated when the classifier detects high-risk content."""

    __tablename__ = "alerts"

    id:          Mapped[int]          = mapped_column(Integer, primary_key=True, index=True)
    alert_id:    Mapped[str]          = mapped_column(String(36), unique=True, index=True)
    student_id:  Mapped[str]          = mapped_column(String(100), index=True)
    severity:    Mapped[str]          = mapped_column(String(10))
    category:    Mapped[str]          = mapped_column(String(50))
    hostname:    Mapped[str]          = mapped_column(String(255))
    url:         Mapped[str | None]   = mapped_column(Text, nullable=True)
    reason:      Mapped[str]          = mapped_column(Text)
    confidence:  Mapped[float]        = mapped_column(Float)
    reviewed:    Mapped[bool]         = mapped_column(Boolean, default=False)
    reviewed_by: Mapped[str | None]   = mapped_column(String(100), nullable=True)
    timestamp:   Mapped[datetime]     = mapped_column(DateTime(timezone=True), index=True)
