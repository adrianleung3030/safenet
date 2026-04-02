"""
SafeNet ML classification engine.

Production implementation uses trained models (e.g. fine-tuned DistilBERT for
text classification, ResNet for image classification).  This reference
implementation uses keyword-based heuristics that are deterministic, fast, and
demonstrate the correct interface without requiring GPU infrastructure.

Each classifier returns a list of (ContentCategory, confidence) pairs.
The highest-confidence category wins.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

from app.schemas import CategoryScore, ClassificationTarget, ContentCategory


# ── Keyword rules ─────────────────────────────────────────────────────────────

# Map of category → keyword patterns.
# In production these rules are replaced by ML model inference.
_KEYWORD_RULES: dict[ContentCategory, list[str]] = {
    ContentCategory.adult: [
        "porn", "xxx", "adult content", "nude", "explicit", "onlyfans",
        "escort", "sex", "erotic",
    ],
    ContentCategory.self_harm: [
        "suicide", "self harm", "self-harm", "cut myself", "end my life",
        "kill myself", "overdose", "methods of suicide", "how to die",
        "don't want to live", "want to die",
    ],
    ContentCategory.cyberbullying: [
        "kill yourself", "kys", "you're ugly", "nobody likes you",
        "you should die", "loser", "fat pig", "worthless",
    ],
    ContentCategory.violence: [
        "bomb", "shooting", "attack school", "bring a weapon",
        "hurt someone", "stab", "shoot", "terrorism",
    ],
    ContentCategory.gambling: [
        "casino", "poker", "bet", "gambling", "slots", "roulette",
        "blackjack", "sports bet", "wagering",
    ],
    ContentCategory.social: [
        "tiktok", "instagram", "snapchat", "facebook", "twitter",
        "discord", "reddit", "tumblr",
    ],
    ContentCategory.gaming: [
        "roblox", "fortnite", "minecraft", "steam", "gaming",
        "play game", "esports", "twitch",
    ],
    ContentCategory.streaming: [
        "netflix", "youtube", "twitch", "disney+", "prime video",
        "streaming", "watch movie", "watch tv",
    ],
    ContentCategory.education: [
        "khan academy", "coursera", "homework", "study", "education",
        "assignment", "mathematics", "science project", "research",
    ],
}

# Domain → category fast lookup (for URL classification).
_DOMAIN_CATEGORIES: dict[str, ContentCategory] = {
    "tiktok.com":       ContentCategory.social,
    "instagram.com":    ContentCategory.social,
    "snapchat.com":     ContentCategory.social,
    "facebook.com":     ContentCategory.social,
    "twitter.com":      ContentCategory.social,
    "discord.com":      ContentCategory.social,
    "reddit.com":       ContentCategory.social,
    "roblox.com":       ContentCategory.gaming,
    "miniclip.com":     ContentCategory.gaming,
    "steam.com":        ContentCategory.gaming,
    "bet365.com":       ContentCategory.gambling,
    "pokerstars.com":   ContentCategory.gambling,
    "netflix.com":      ContentCategory.streaming,
    "youtube.com":      ContentCategory.streaming,
    "khanacademy.org":  ContentCategory.education,
    "education.gov.au": ContentCategory.education,
}

# Categories that require an immediate alert regardless of confidence threshold.
_ALERT_CATEGORIES = {
    ContentCategory.self_harm,
    ContentCategory.cyberbullying,
    ContentCategory.violence,
}

# Confidence threshold above which an alert is raised.
_ALERT_THRESHOLD = 0.65


# ── Public interface ──────────────────────────────────────────────────────────

@dataclass
class ClassificationResult:
    category:   ContentCategory
    confidence: float
    alert:      bool
    reason:     str | None
    scores:     list[CategoryScore]


def classify(
    target:   ClassificationTarget,
    content:  str,
    hostname: str | None = None,
) -> ClassificationResult:
    """
    Classify content and return a result.

    Args:
        target:   What kind of content this is.
        content:  The text / URL / base64 image to classify.
        hostname: Source hostname (used to cross-check URL classification).

    Returns:
        A :class:`ClassificationResult` with the top category and all scores.
    """
    if target == ClassificationTarget.url:
        return _classify_url(content, hostname)
    elif target == ClassificationTarget.image:
        return _classify_image(content)
    else:
        # Text-based: content, search_query, ai_prompt all use keyword engine.
        return _classify_text(content, target)


# ── URL classifier ────────────────────────────────────────────────────────────

def _classify_url(url: str, hostname: str | None) -> ClassificationResult:
    """Classify a URL by hostname lookup then keyword matching on the path."""
    host = _extract_host(url) or hostname or ""
    host = host.lstrip("www.")

    # Fast domain lookup first.
    if host in _DOMAIN_CATEGORIES:
        cat = _DOMAIN_CATEGORIES[host]
        scores = _uniform_scores(cat, 0.95)
        return ClassificationResult(
            category=cat,
            confidence=0.95,
            alert=cat in _ALERT_CATEGORIES,
            reason=f"Domain '{host}' matched category {cat.value}",
            scores=scores,
        )

    # Fall back to keyword matching on the full URL.
    return _classify_text(url, ClassificationTarget.url)


def _extract_host(url: str) -> str | None:
    """Extract hostname from a URL string."""
    import urllib.parse
    try:
        parsed = urllib.parse.urlparse(url if "://" in url else f"https://{url}")
        return parsed.hostname
    except Exception:
        return None


# ── Text classifier ───────────────────────────────────────────────────────────

def _classify_text(
    text:   str,
    target: ClassificationTarget,
) -> ClassificationResult:
    """
    Keyword-based text classifier.

    Scores each category by the fraction of its keywords found in the text.
    In production this is replaced by a fine-tuned transformer model.
    """
    lower = text.lower()
    raw_scores: dict[ContentCategory, float] = {}

    for category, keywords in _KEYWORD_RULES.items():
        hits = sum(1 for kw in keywords if kw in lower)
        raw_scores[category] = hits / len(keywords) if keywords else 0.0

    # Normalise so scores sum to 1.0, then scale the top score to [0.5, 1.0].
    total = sum(raw_scores.values()) or 1.0
    norm  = {cat: score / total for cat, score in raw_scores.items()}

    if not norm or max(norm.values()) == 0.0:
        scores = [CategoryScore(category=ContentCategory.unknown, score=1.0)]
        return ClassificationResult(
            category=ContentCategory.unknown,
            confidence=0.5,
            alert=False,
            reason=None,
            scores=scores,
        )

    top_cat, top_raw = max(norm.items(), key=lambda x: x[1])
    # Scale top score to a more intuitive range.
    confidence = min(0.5 + top_raw * 2, 1.0)

    alert  = top_cat in _ALERT_CATEGORIES and confidence >= _ALERT_THRESHOLD
    reason = (
        f"High-risk content detected: {top_cat.value} (confidence {confidence:.0%})"
        if alert else None
    )

    scores = [
        CategoryScore(category=cat, score=round(s, 4))
        for cat, s in sorted(norm.items(), key=lambda x: -x[1])
    ]

    return ClassificationResult(
        category=top_cat,
        confidence=round(confidence, 4),
        alert=alert,
        reason=reason,
        scores=scores,
    )


# ── Image classifier ──────────────────────────────────────────────────────────

def _classify_image(base64_content: str) -> ClassificationResult:
    """
    Image NSFW classifier stub.

    Production implementation uses a fine-tuned ResNet or CLIP model.
    This stub always returns 'unknown'; replace with actual model inference.
    """
    # In production:
    # import torch
    # from transformers import pipeline
    # classifier = pipeline("image-classification", model="Falconsai/nsfw_image_detection")
    # result = classifier(image)
    return ClassificationResult(
        category=ContentCategory.unknown,
        confidence=0.5,
        alert=False,
        reason="Image classification model not loaded (stub)",
        scores=[CategoryScore(category=ContentCategory.unknown, score=1.0)],
    )


# ── Helpers ───────────────────────────────────────────────────────────────────

def _uniform_scores(top: ContentCategory, confidence: float) -> list[CategoryScore]:
    """Build a score list with one dominant category and small uniform residuals."""
    residual = (1.0 - confidence) / (len(ContentCategory) - 1)
    return [
        CategoryScore(
            category=cat,
            score=round(confidence if cat == top else residual, 4),
        )
        for cat in ContentCategory
    ]
