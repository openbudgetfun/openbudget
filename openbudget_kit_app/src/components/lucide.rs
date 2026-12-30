//! The Skribble icons the app draws: Lucide icons with Skribble's rough pass,
//! vendored from `skribble_icons_lucide`, on Lucide's
//! 24-point grid. Each constant is named after its Lucide icon.
//!
//! Lucide (<https://lucide.dev>) is licensed under the ISC License:
//!
//! > Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as
//! > part of Feather (MIT). All other copyright (c) for Lucide are held by
//! > Lucide Contributors 2022.
//! >
//! > Permission to use, copy, modify, and/or distribute this software for any
//! > purpose with or without fee is hereby granted, provided that the above
//! > copyright notice and this permission notice appear in all copies.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! > WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! > MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! > ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! > WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! > ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR
//! > IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//!
//! The rough pass is Skribble's, MIT, copyright OpenBudget.

/// One rough-drawn icon.
pub(crate) struct Glyph {
	/// The Lucide icon's name.
	pub(crate) name: &'static str,
	/// Its pen strokes, drawn in order.
	pub(crate) strokes: &'static [Stroke],
}

/// One path of an icon: absolute `M`, `C` and `Z` commands.
pub(crate) struct Stroke {
	/// The SVG path data.
	pub(crate) path: &'static str,
	/// Whether the path is also filled, as Lucide's dots are.
	pub(crate) filled: bool,
}

/// Lucide `arrow-down`.
pub(crate) const ARROW_DOWN: Glyph = Glyph {
	name: "arrow-down",
	strokes: &[Stroke {
		path: "M12 5C11.3 9.667 12.7 14.333 12 19M19 12C16.172 13.838 14.828 17.162 12 19C10.162 16.172 6.838 14.828 5 12",
		filled: false,
	}],
};

/// Lucide `arrow-left-right`.
pub(crate) const ARROW_LEFT_RIGHT: Glyph = Glyph {
	name: "arrow-left-right",
	strokes: &[Stroke {
		path: "M8 3C6.172 3.838 5.828 6.162 4 7C4.838 8.828 7.162 9.172 8 11M4 7C9.333 7.7 14.667 6.3 20 7M16 21C17.828 20.162 18.172 17.838 20 17C19.162 15.172 16.838 14.828 16 13M20 17C14.667 16.3 9.333 17.7 4 17",
		filled: false,
	}],
};

/// Lucide `arrow-right`.
pub(crate) const ARROW_RIGHT: Glyph = Glyph {
	name: "arrow-right",
	strokes: &[Stroke {
		path: "M5 12C9.667 12.7 14.333 11.3 19 12M12 5C13.838 7.828 17.162 9.172 19 12C16.172 13.838 14.828 17.162 12 19",
		filled: false,
	}],
};

/// Lucide `arrow-right-to-line`.
pub(crate) const ARROW_RIGHT_TO_LINE: Glyph = Glyph {
	name: "arrow-right-to-line",
	strokes: &[Stroke {
		path: "M17 12C12.333 11.3 7.667 12.7 3 12M11 18C13.495 16.495 14.505 13.505 17 12C15.495 9.505 12.505 8.495 11 6M21 5C20.3 9.667 21.7 14.333 21 19",
		filled: false,
	}],
};

/// Lucide `arrow-up`.
pub(crate) const ARROW_UP: Glyph = Glyph {
	name: "arrow-up",
	strokes: &[Stroke {
		path: "M5 12C7.828 10.162 9.172 6.838 12 5C13.838 7.828 17.162 9.172 19 12M12 19C12.7 14.333 11.3 9.667 12 5",
		filled: false,
	}],
};

/// Lucide `badge-percent`.
pub(crate) const BADGE_PERCENT: Glyph = Glyph {
	name: "badge-percent",
	strokes: &[Stroke {
		path: "M3.85 8.62C3.862 7.374 3.652 5.799 4.929 4.922C5.988 4.263 7.205 3.242 8.63 3.85C9.519 2.981 10.482 1.724 12 2.005C13.211 2.286 14.789 2.42 15.37 3.85C16.618 3.858 18.196 3.646 19.076 4.924C19.737 5.983 20.76 7.203 20.15 8.63C21.019 9.519 22.276 10.482 21.995 12C21.714 13.211 21.58 14.789 20.15 15.37C20.141 16.616 20.354 18.191 19.078 19.071C18.021 19.731 16.806 20.755 15.38 20.15C14.491 21.023 13.527 22.284 12.005 22.003C10.792 21.722 9.21 21.585 8.63 20.15C7.384 20.141 5.809 20.354 4.929 19.078C4.269 18.021 3.245 16.806 3.85 15.38C2.973 14.492 1.707 13.526 1.989 12C2.271 10.784 2.41 9.198 3.85 8.62M15 9C12.505 10.505 11.495 13.495 9 15M9 9C9.003 9.001 9.007 8.999 9.01 9M15 15C15.003 15.001 15.007 14.999 15.01 15",
		filled: false,
	}],
};

/// Lucide `bell`.
pub(crate) const BELL: Glyph = Glyph {
	name: "bell",
	strokes: &[
		Stroke {
			path: "M10.3 21C10.6 21.6 11.3 22 12 22C12.7 22 13.4 21.6 13.7 21",
			filled: false,
		},
		Stroke {
			path: "M3.3 15.3C3 15.6 2.9 16 3.1 16.4C3.2 16.8 3.6 17 4 17C9.3 17.7 14.7 16.3 20 17C20.4 17 20.8 16.8 20.9 16.4C21.1 16 21 15.6 20.7 15.3C19.8 13.8 17.6 12.6 18 8C18.3 4.4 15 2.3 12 2C8.4 1.7 6.3 5 6 8C5.6 12.4 5 14.1 3.3 15.3",
			filled: false,
		},
	],
};

/// Lucide `book-open`.
pub(crate) const BOOK_OPEN: Glyph = Glyph {
	name: "book-open",
	strokes: &[Stroke {
		path: "M12 5C11.3 10.333 12.7 15.667 12 21M20.001 19C21.272 19.166 21.833 17.938 22 17C22.7 13 21.3 9 22 5C22.167 3.729 20.939 3.167 20.001 3C18.667 2.501 17.334 3.501 16 3.002C14.26 2.668 13.111 4.075 12 5C11.222 3.408 9.407 3.333 8 3C6.667 2.5 5.333 3.5 4 3C2.729 2.833 2.167 4.062 2 5C1.3 9 2.7 13 2 17C1.833 18.271 3.061 18.833 3.999 19C5.333 19.5 6.666 18.5 8 19C9.407 19.333 11.222 19.408 12 21C13.111 20.074 14.26 18.667 16 19C17.334 19.5 18.667 18.5 20.001 19Z",
		filled: false,
	}],
};

/// Lucide `camera`.
pub(crate) const CAMERA: Glyph = Glyph {
	name: "camera",
	strokes: &[
		Stroke {
			path: "M13.997 4C14.645 4.147 15.495 4.257 15.757 5.05C15.806 5.411 16.194 5.589 16.243 5.95C16.505 6.743 17.355 6.853 18.003 7C18.669 7.25 19.334 6.75 20 7C20.938 7.167 22.167 7.729 22 9C21.3 12 22.7 15 22 18C21.833 18.938 21.271 20.167 20 20C14.667 19.3 9.333 20.7 4 20C3.062 19.833 1.833 19.271 2 18C2.7 15 1.3 12 2 9C2.167 8.062 2.729 6.833 4 7C4.666 7.25 5.331 6.75 5.997 7C6.819 7.147 7.319 6.451 7.756 5.952C8.032 5.712 7.969 5.288 8.245 5.048C8.682 4.549 9.182 3.853 10.004 4C11.335 4.499 12.666 3.501 13.997 4Z",
			filled: false,
		},
		Stroke {
			path: "M9 13C8.75 14.907 10.593 15.75 12 16C13.907 16.25 14.75 14.407 15 13C15.25 11.093 13.407 10.25 12 10C10.093 9.75 9.25 11.593 9 13C9 13 9 13 9 13Z",
			filled: false,
		},
	],
};

/// Lucide `chart-column`.
pub(crate) const CHART_COLUMN: Glyph = Glyph {
	name: "chart-column",
	strokes: &[Stroke {
		path: "M3 3C2.3 8.333 3.7 13.667 3 19C2.833 20.271 4.062 20.833 5 21C10.333 21.7 15.667 20.3 21 21M18 17C18.7 14.333 17.3 11.667 18 9M13 17C13.7 13 12.3 9 13 5M8 17C8.375 16 7.625 15 8 14",
		filled: false,
	}],
};

/// Lucide `check`.
pub(crate) const CHECK: Glyph = Glyph {
	name: "check",
	strokes: &[Stroke {
		path: "M20 6C15.838 9.172 13.162 13.828 9 17C7.828 14.838 5.172 14.162 4 12",
		filled: false,
	}],
};

/// Lucide `chevron-down`.
pub(crate) const CHEVRON_DOWN: Glyph = Glyph {
	name: "chevron-down",
	strokes: &[Stroke {
		path: "M6 9C7.505 11.495 10.495 12.505 12 15C14.495 13.495 15.505 10.505 18 9",
		filled: false,
	}],
};

/// Lucide `chevron-left`.
pub(crate) const CHEVRON_LEFT: Glyph = Glyph {
	name: "chevron-left",
	strokes: &[Stroke {
		path: "M15 18C13.495 15.505 10.505 14.495 9 12C11.495 10.495 12.505 7.505 15 6",
		filled: false,
	}],
};

/// Lucide `chevron-right`.
pub(crate) const CHEVRON_RIGHT: Glyph = Glyph {
	name: "chevron-right",
	strokes: &[Stroke {
		path: "M9 18C11.495 16.495 12.505 13.505 15 12C13.495 9.505 10.505 8.495 9 6",
		filled: false,
	}],
};

/// Lucide `chevron-up`: `chevron-down` turned over.
pub(crate) const CHEVRON_UP: Glyph = Glyph {
	name: "chevron-up",
	strokes: &[Stroke {
		path: "M6 15C7.505 12.505 10.495 11.495 12 9C14.495 10.505 15.505 13.495 18 15",
		filled: false,
	}],
};

/// Lucide `circle`.
pub(crate) const CIRCLE: Glyph = Glyph {
	name: "circle",
	strokes: &[Stroke {
		path: "M2 12C1.717 17.806 6.76 21.717 12 22C17.806 22.283 21.717 17.24 22 12C22.283 6.194 17.24 2.283 12 2C6.194 1.717 2.283 6.76 2 12C2 12 2 12 2 12Z",
		filled: false,
	}],
};

/// Lucide `circle-help`.
pub(crate) const CIRCLE_HELP: Glyph = Glyph {
	name: "circle-help",
	strokes: &[
		Stroke {
			path: "M2 12C1.717 17.806 6.76 21.717 12 22C17.806 22.283 21.717 17.24 22 12C22.283 6.194 17.24 2.283 12 2C6.194 1.717 2.283 6.76 2 12C2 12 2 12 2 12Z",
			filled: false,
		},
		Stroke {
			path: "M9.09 9C9.739 7.898 10.822 6.513 12.427 7.039C13.622 7.494 15.169 8.329 14.92 10C14.67 11.75 12.17 13.25 11.92 13M12 17C12.003 17.001 12.007 16.999 12.01 17",
			filled: false,
		},
	],
};

/// Lucide `copy`.
pub(crate) const COPY: Glyph = Glyph {
	name: "copy",
	strokes: &[
		Stroke {
			path: "M10 8C13.333 8.7 16.667 7.3 20 8C20.938 8.167 22.167 8.729 22 10C21.3 13.333 22.7 16.667 22 20C21.833 20.938 21.271 22.167 20 22C16.667 21.3 13.333 22.7 10 22C9.062 21.833 7.833 21.271 8 20C8.7 16.667 7.3 13.333 8 10C8.167 9.062 8.729 7.833 10 8Z",
			filled: false,
		},
		Stroke {
			path: "M4 16C3.067 15.833 1.833 15.267 2 14C2.7 10.667 1.3 7.333 2 4C2.167 3.067 2.733 1.833 4 2C7.333 2.7 10.667 1.3 14 2C14.933 2.167 16.167 2.733 16 4",
			filled: false,
		},
	],
};

/// Lucide `corner-right-down`.
pub(crate) const CORNER_RIGHT_DOWN: Glyph = Glyph {
	name: "corner-right-down",
	strokes: &[
		Stroke {
			path: "M10 15C11.172 17.162 13.828 17.838 15 20C17.162 18.828 17.838 16.172 20 15",
			filled: false,
		},
		Stroke {
			path: "M4 4C6.333 4.7 8.667 3.3 11 4C12.926 4.283 15.283 5.508 15 8C14.3 12 15.7 16 15 20",
			filled: false,
		},
	],
};

/// Lucide `diff`.
pub(crate) const DIFF: Glyph = Glyph {
	name: "diff",
	strokes: &[Stroke {
		path: "M12 3C11.3 7.667 12.7 12.333 12 17M5 10C9.667 10.7 14.333 9.3 19 10M5 21C9.667 21.7 14.333 20.3 19 21",
		filled: false,
	}],
};

/// Lucide `ellipsis`.
pub(crate) const ELLIPSIS: Glyph = Glyph {
	name: "ellipsis",
	strokes: &[
		Stroke {
			path: "M11 12C10.917 12.636 11.531 12.917 12 13C12.636 13.083 12.917 12.469 13 12C13.083 11.364 12.469 11.083 12 11C11.364 10.917 11.083 11.531 11 12Z",
			filled: false,
		},
		Stroke {
			path: "M18 12C17.917 12.636 18.531 12.917 19 13C19.636 13.083 19.917 12.469 20 12C20.083 11.364 19.469 11.083 19 11C18.364 10.917 18.083 11.531 18 12Z",
			filled: false,
		},
		Stroke {
			path: "M4 12C3.917 12.636 4.531 12.917 5 13C5.636 13.083 5.917 12.469 6 12C6.083 11.364 5.469 11.083 5 11C4.364 10.917 4.083 11.531 4 12Z",
			filled: false,
		},
	],
};

/// Lucide `import`.
pub(crate) const IMPORT: Glyph = Glyph {
	name: "import",
	strokes: &[
		Stroke {
			path: "M12 3C11.3 7 12.7 11 12 15M8 11C8.838 12.828 11.162 13.172 12 15C13.828 14.162 14.172 11.838 16 11",
			filled: false,
		},
		Stroke {
			path: "M8 5C6.667 4.5 5.333 5.5 4 5C2.729 4.833 2.167 6.062 2 7C1.3 10.333 2.7 13.667 2 17C1.833 18.271 3.062 18.833 4 19C9.333 19.7 14.667 18.3 20 19C21.271 19.167 21.833 17.938 22 17C22.7 13.667 21.3 10.333 22 7C22.167 5.729 20.938 5.167 20 5C18.667 4.5 17.333 5.5 16 5",
			filled: false,
		},
	],
};

/// Lucide `landmark`.
pub(crate) const LANDMARK: Glyph = Glyph {
	name: "landmark",
	strokes: &[Stroke {
		path: "M10 18C10.7 15.667 9.3 13.333 10 11M11.119 2.205C11.675 2.079 12.325 1.786 12.881 2.205C15.186 4.115 18.416 4.141 20.721 6.051C20.883 6.176 21.088 6.364 20.988 6.613C20.903 6.8 20.765 7.041 20.5 7C14.833 6.3 9.167 7.7 3.5 7C3.3 6.959 3.033 6.88 3.013 6.613C3.007 6.409 3.024 6.131 3.28 6.051C6.201 5.397 8.198 2.859 11.119 2.205ZM14 18C14.7 15.667 13.3 13.333 14 11M18 18C18.7 15.667 17.3 13.333 18 11M3 22C9 22.7 15 21.3 21 22M6 18C6.7 15.667 5.3 13.333 6 11",
		filled: false,
	}],
};

/// Lucide `lock`.
pub(crate) const LOCK: Glyph = Glyph {
	name: "lock",
	strokes: &[
		Stroke {
			path: "M5 11C9.667 11.7 14.333 10.3 19 11C19.938 11.167 21.167 11.729 21 13C20.3 15.333 21.7 17.667 21 20C20.833 20.938 20.271 22.167 19 22C14.333 21.3 9.667 22.7 5 22C4.062 21.833 2.833 21.271 3 20C3.7 17.667 2.3 15.333 3 13C3.167 12.062 3.729 10.833 5 11Z",
			filled: false,
		},
		Stroke {
			path: "M7 11C7.5 9.667 6.5 8.333 7 7C7.283 4.521 8.956 1.717 12 2C14.479 2.283 17.283 3.956 17 7C16.5 8.333 17.5 9.667 17 11",
			filled: false,
		},
	],
};

/// Lucide `log-out`.
pub(crate) const LOG_OUT: Glyph = Glyph {
	name: "log-out",
	strokes: &[Stroke {
		path: "M16 17C18.162 15.828 18.838 13.172 21 12C19.828 9.838 17.172 9.162 16 7M21 12C17 11.3 13 12.7 9 12M9 21C7.667 20.5 6.333 21.5 5 21C4.062 20.833 2.833 20.271 3 19C3.7 14.333 2.3 9.667 3 5C3.167 4.062 3.729 2.833 5 3C6.333 3.5 7.667 2.5 9 3",
		filled: false,
	}],
};

/// Lucide `mail`.
pub(crate) const MAIL: Glyph = Glyph {
	name: "mail",
	strokes: &[
		Stroke {
			path: "M22 7C18.627 8.319 16.382 11.408 13.009 12.727C12.388 12.92 11.621 13.255 11 12.727C8.376 10.227 4.624 9.5 2 7",
			filled: false,
		},
		Stroke {
			path: "M4 4C9.333 4.7 14.667 3.3 20 4C20.938 4.167 22.167 4.729 22 6C21.3 10 22.7 14 22 18C21.833 18.938 21.271 20.167 20 20C14.667 19.3 9.333 20.7 4 20C3.062 19.833 1.833 19.271 2 18C2.7 14 1.3 10 2 6C2.167 5.062 2.729 3.833 4 4C4 4 4 4 4 4Z",
			filled: false,
		},
	],
};

/// Lucide `message-square-more`.
pub(crate) const MESSAGE_SQUARE_MORE: Glyph = Glyph {
	name: "message-square-more",
	strokes: &[Stroke {
		path: "M22 17C21.833 17.938 21.271 19.167 20 19C15.609 18.3 11.219 19.7 6.828 19C6.249 18.882 5.838 19.329 5.414 19.586C4.405 20.045 4.221 21.329 3.212 21.788C2.996 21.927 2.716 22.116 2.438 21.942C2.228 21.795 1.945 21.61 2 21.286C2.7 15.857 1.3 10.429 2 5C2.167 4.062 2.729 2.833 4 3C9.333 3.7 14.667 2.3 20 3C20.938 3.167 22.167 3.729 22 5C21.3 9 22.7 13 22 17ZM12 11C12.003 11.001 12.007 10.999 12.01 11M16 11C16.003 11.001 16.007 10.999 16.01 11M8 11C8.003 11.001 8.007 10.999 8.01 11",
		filled: false,
	}],
};

/// Lucide `panel-left-close`.
pub(crate) const PANEL_LEFT_CLOSE: Glyph = Glyph {
	name: "panel-left-close",
	strokes: &[
		Stroke {
			path: "M5 3C9.667 3.7 14.333 2.3 19 3C19.938 3.167 21.167 3.729 21 5C20.3 9.667 21.7 14.333 21 19C20.833 19.938 20.271 21.167 19 21C14.333 20.3 9.667 21.7 5 21C4.062 20.833 2.833 20.271 3 19C3.7 14.333 2.3 9.667 3 5C3.167 4.062 3.729 2.833 5 3Z",
			filled: false,
		},
		Stroke {
			path: "M9 3C8.3 9 9.7 15 9 21M16 15C15.375 13.625 13.625 13.375 13 12C14.375 11.375 14.625 9.625 16 9",
			filled: false,
		},
	],
};

/// Lucide `panel-left-open`.
pub(crate) const PANEL_LEFT_OPEN: Glyph = Glyph {
	name: "panel-left-open",
	strokes: &[
		Stroke {
			path: "M5 3C9.667 3.7 14.333 2.3 19 3C19.938 3.167 21.167 3.729 21 5C20.3 9.667 21.7 14.333 21 19C20.833 19.938 20.271 21.167 19 21C14.333 20.3 9.667 21.7 5 21C4.062 20.833 2.833 20.271 3 19C3.7 14.333 2.3 9.667 3 5C3.167 4.062 3.729 2.833 5 3Z",
			filled: false,
		},
		Stroke {
			path: "M9 3C8.3 9 9.7 15 9 21M14 9C14.625 10.375 16.375 10.625 17 12C15.625 12.625 15.375 14.375 14 15",
			filled: false,
		},
	],
};

/// Lucide `paperclip`.
pub(crate) const PAPERCLIP: Glyph = Glyph {
	name: "paperclip",
	strokes: &[Stroke {
		path: "M16 6C12.695 8.372 10.891 12.214 7.586 14.586C6.569 15.367 7.041 16.634 7.586 17.415C8.367 18.432 9.634 17.96 10.415 17.415C13.72 15.043 15.524 11.201 18.829 8.829C20.791 7.267 19.991 4.734 18.829 3.172C17.267 1.21 14.734 2.01 13.172 3.172C9.879 5.532 8.086 9.363 4.793 11.723C2.871 13.129 3.035 15.56 3.201 17.537C3.471 19.903 5.663 20.965 7.464 21.8C9.653 22.738 11.661 21.359 13.278 20.208C16.571 17.848 18.364 14.017 21.657 11.657",
		filled: false,
	}],
};

/// Lucide `pen-line`.
pub(crate) const PEN_LINE: Glyph = Glyph {
	name: "pen-line",
	strokes: &[Stroke {
		path: "M13 21C15.667 21.7 18.333 20.3 21 21M21.174 6.812C22.607 5.711 21.942 3.927 21.174 2.826C20.074 1.393 18.289 2.057 17.188 2.825C12.244 6.78 8.786 12.219 3.842 16.174C3.541 16.364 3.507 16.732 3.342 17.004C2.358 18.29 3.005 20.07 2.021 21.356C1.927 21.543 2.058 21.713 2.147 21.853C2.267 22.024 2.478 21.99 2.644 21.978C4.26 22.082 5.381 20.554 6.997 20.658C7.352 20.632 7.554 20.323 7.827 20.161C12.771 16.206 16.23 10.767 21.174 6.812Z",
		filled: false,
	}],
};

/// Lucide `plus`.
pub(crate) const PLUS: Glyph = Glyph {
	name: "plus",
	strokes: &[Stroke {
		path: "M5 12C9.667 12.7 14.333 11.3 19 12M12 5C11.3 9.667 12.7 14.333 12 19",
		filled: false,
	}],
};

/// Lucide `refresh-cw`.
pub(crate) const REFRESH_CW: Glyph = Glyph {
	name: "refresh-cw",
	strokes: &[
		Stroke {
			path: "M3 12C3.283 7.312 6.747 2.717 12 3C14.365 3.38 17.082 3.621 18.74 5.74C19.211 6.776 20.529 6.964 21 8",
			filled: false,
		},
		Stroke {
			path: "M21 3C20.375 4.667 21.625 6.333 21 8C19.333 7.375 17.667 8.625 16 8M21 12C20.717 16.688 17.253 21.283 12 21C9.635 20.62 6.918 20.379 5.26 18.26C4.789 17.224 3.471 17.036 3 16",
			filled: false,
		},
		Stroke {
			path: "M8 16C6.333 15.375 4.667 16.625 3 16C2.375 17.667 3.625 19.333 3 21",
			filled: false,
		},
	],
};

/// Lucide `repeat`.
pub(crate) const REPEAT: Glyph = Glyph {
	name: "repeat",
	strokes: &[
		Stroke {
			path: "M17 2C17.838 3.828 20.162 4.172 21 6C19.172 6.838 18.828 9.162 17 10",
			filled: false,
		},
		Stroke {
			path: "M3 11C3.125 10.667 2.875 10.333 3 10C3.283 8.074 4.508 5.717 7 6C11.667 6.7 16.333 5.3 21 6M7 22C6.162 20.172 3.838 19.828 3 18C4.828 17.162 5.172 14.838 7 14",
			filled: false,
		},
		Stroke {
			path: "M21 13C20.875 13.333 21.125 13.667 21 14C20.717 15.926 19.492 18.283 17 18C12.333 17.3 7.667 18.7 3 18",
			filled: false,
		},
	],
};

/// Lucide `search`.
pub(crate) const SEARCH: Glyph = Glyph {
	name: "search",
	strokes: &[
		Stroke {
			path: "M21 21C20.048 19.058 17.612 18.602 16.66 16.66",
			filled: false,
		},
		Stroke {
			path: "M3 11C2.717 15.701 6.865 18.717 11 19C15.701 19.283 18.717 15.135 19 11C19.283 6.299 15.135 3.283 11 3C6.299 2.717 3.283 6.865 3 11C3 11 3 11 3 11Z",
			filled: false,
		},
	],
};

/// Lucide `settings`.
pub(crate) const SETTINGS: Glyph = Glyph {
	name: "settings",
	strokes: &[
		Stroke {
			path: "M9.671 4.136C9.962 3.129 10.617 1.823 12 2.017C13.031 2.212 14.392 2.741 14.33 4.136C14.245 4.993 14.982 5.479 15.491 5.957C16.144 6.518 16.965 6.193 17.649 6.051C18.665 5.803 20.12 5.719 20.643 7.011C20.989 7.998 21.214 9.438 19.979 10.084C19.195 10.439 19.143 11.32 18.983 11.999C18.823 12.845 19.514 13.394 19.979 13.915C20.702 14.671 21.501 15.89 20.643 16.988C19.96 17.781 18.825 18.695 17.649 17.948C16.95 17.446 16.16 17.841 15.491 18.042C14.679 18.327 14.549 19.2 14.33 19.863C14.039 20.87 13.384 22.176 12 21.982C10.97 21.787 9.609 21.258 9.671 19.863C9.756 19.006 9.019 18.52 8.509 18.042C7.856 17.481 7.035 17.805 6.351 17.948C5.335 18.196 3.88 18.28 3.357 16.988C3.011 16.001 2.786 14.561 4.021 13.915C4.805 13.56 4.857 12.679 5.017 11.999C5.177 11.154 4.486 10.605 4.021 10.084C3.3 9.327 2.501 8.11 3.359 7.013C4.041 6.22 5.174 5.306 6.35 6.051C7.049 6.553 7.839 6.158 8.508 5.957C9.32 5.672 9.45 4.799 9.669 4.136",
			filled: false,
		},
		Stroke {
			path: "M9 12C8.75 13.907 10.593 14.75 12 15C13.907 15.25 14.75 13.407 15 12C15.25 10.093 13.407 9.25 12 9C10.093 8.75 9.25 10.593 9 12C9 12 9 12 9 12Z",
			filled: false,
		},
	],
};

/// Lucide `triangle-alert`.
pub(crate) const TRIANGLE_ALERT: Glyph = Glyph {
	name: "triangle-alert",
	strokes: &[Stroke {
		path: "M21.73 18C19.671 12.986 15.789 9.014 13.73 4C13.459 3.228 12.626 3.131 11.99 2.986C11.185 2.841 10.69 3.518 10.25 4C6.976 8.319 5.524 13.681 2.25 18C1.724 18.622 2.06 19.387 2.254 20.008C2.533 20.773 3.365 20.861 4 21C9.333 21.7 14.667 20.3 20 21C20.798 21.143 21.29 20.474 21.731 19.999C22.254 19.38 21.92 18.619 21.73 18M12 9C11.5 10.333 12.5 11.667 12 13M12 17C12.003 17.001 12.007 16.999 12.01 17",
		filled: false,
	}],
};

/// Lucide `wallet`.
pub(crate) const WALLET: Glyph = Glyph {
	name: "wallet",
	strokes: &[
		Stroke {
			path: "M19 7C19.375 6 18.625 5 19 4C19.083 3.364 18.469 3.083 18 3C13.667 2.3 9.333 3.7 5 3C3.729 2.833 3.167 4.062 3 5C2.833 6.271 4.062 6.833 5 7C10 7.7 15 6.3 20 7C20.469 7.083 21.083 7.364 21 8C20.5 9.333 21.5 10.667 21 12C20 11.625 19 12.375 18 12C16.729 11.833 16.167 13.062 16 14C15.833 15.271 17.062 15.833 18 16C19 16.375 20 15.625 21 16C21.636 16.083 21.917 15.469 22 15C22.25 14.333 21.75 13.667 22 13C22.083 12.364 21.469 12.083 21 12",
			filled: false,
		},
		Stroke {
			path: "M3 5C2.3 9.667 3.7 14.333 3 19C2.833 20.271 4.062 20.833 5 21C10 21.7 15 20.3 20 21C20.636 21.083 20.917 20.469 21 20C21.5 18.667 20.5 17.333 21 16",
			filled: false,
		},
	],
};

/// Lucide `x`.
pub(crate) const X: Glyph = Glyph {
	name: "x",
	strokes: &[Stroke {
		path: "M18 6C13.505 9.505 10.495 14.495 6 18M6 6C9.505 10.495 14.495 13.505 18 18",
		filled: false,
	}],
};

/// Lucide `receipt-text`.
pub(crate) const RECEIPT_TEXT: Glyph = Glyph {
	name: "receipt-text",
	strokes: &[Stroke {
		path: "M4 2C3.667 8.667 4.333 15.333 4 22C4.667 21.333 5.333 20.667 6 20C6.667 20.667 7.333 21.333 8 22C8.667 21.333 9.333 20.667 10 20C10.667 20.667 11.333 21.333 12 22C12.667 21.333 13.333 20.667 14 20C14.667 20.667 15.333 21.333 16 22C16.667 21.333 17.333 20.667 18 20C18.667 20.667 19.333 21.333 20 22C20.333 15.333 19.667 8.667 20 2C19.333 2.667 18.667 3.333 18 4C17.333 3.333 16.667 2.667 16 2C15.333 2.667 14.667 3.333 14 4C13.333 3.333 12.667 2.667 12 2C11.333 2.667 10.667 3.333 10 4C9.333 3.333 8.667 2.667 8 2C7.333 2.667 6.667 3.333 6 4C5.333 3.333 4.667 2.667 4 2ZM8 8C10.667 7.7 13.333 8.3 16 8M8 12C10.667 12.3 13.333 11.7 16 12M8 16C9.667 15.8 11.333 16.2 13 16",
		filled: false,
	}],
};
pub(crate) const HOUSE: Glyph = Glyph {
	name: "house",
	strokes: &[
		Stroke {
			path: "M15 21C15.7 18.3 14.3 15.7 15 13C15 12.4 14.6 12 14 12C12.7 11.5 11.3 12.5 10 12C9.4 12 9 12.4 9 13C8.3 15.7 9.7 18.3 9 21",
			filled: false,
		},
		Stroke {
			path: "M3 10C3 9.4 3.3 8.9 3.7 8.5C6.5 7 7.9 3.9 10.7 2.5C11.5 2.1 12.5 1.6 13.3 2.5C15.2 5 18.4 5.9 20.3 8.5C20.7 8.9 21 9.4 21 10C20.3 13 21.7 16 21 19C20.8 19.9 20.3 21.2 19 21C14.3 20.3 9.7 21.7 5 21C4.1 20.8 2.8 20.3 3 19C3.7 16 2.3 13 3 10Z",
			filled: false,
		},
	],
};
pub(crate) const CAR: Glyph = Glyph {
	name: "car",
	strokes: &[
		Stroke {
			path: "M19 17C19.7 17.3 20.3 16.8 21 17C21.6 17 22 16.6 22 16C22.4 15 21.6 14 22 13C22.2 12 21.1 11.4 20.5 11.1C18.8 10.2 15.9 10.4 16 10C16.2 9.8 14.5 8.8 13.8 7.7C13.3 7.3 12.7 7 12 7C9.7 6.3 7.3 7.7 5 7C4.4 7 3.9 7.4 3.6 7.9C2.8 8.7 3 10 2.2 10.8C2.1 11.2 2 11.6 2 12C1.5 13.3 2.5 14.7 2 16C2 16.6 2.4 17 3 17C3.7 17.3 4.3 16.8 5 17",
			filled: false,
		},
		Stroke {
			path: "M5 17C4.8 18.3 6.1 18.8 7 19C8.3 19.2 8.8 17.9 9 17C9.2 15.7 7.9 15.2 7 15C5.7 14.8 5.2 16.1 5 17Z",
			filled: false,
		},
		Stroke {
			path: "M9 17C11 17.7 13 16.3 15 17",
			filled: false,
		},
		Stroke {
			path: "M15 17C14.8 18.3 16.1 18.8 17 19C18.3 19.2 18.8 17.9 19 17C19.2 15.7 17.9 15.2 17 15C15.7 14.8 15.2 16.1 15 17Z",
			filled: false,
		},
	],
};
pub(crate) const HAMMER: Glyph = Glyph {
	name: "hammer",
	strokes: &[
		Stroke {
			path: "M15 12C11.4 14.6 9.2 18.7 5.6 21.4C4.8 22 3.5 22.5 2.6 21.4C2 20.5 1.5 19.2 2.6 18.4C6.2 15.7 8.4 11.6 12 9M18 15C19.8 14.2 20.2 11.8 22 11",
			filled: false,
		},
		Stroke {
			path: "M21.5 11.5C21.1 10.6 20 10.5 19.6 9.6C19.2 9.2 19 8.7 19 8.2C19 8.067 19 7.933 19 7.8C19 7.3 18.8 6.8 18.4 6.4C18.1 5.7 17.1 5.5 16.8 4.8C15.8 3.3 14 3.4 12.5 3C11.3 2.6 10.2 3.4 9 3C9.4 3.4 9.8 3.8 10.2 4.2C11 5.5 12.4 6.7 12 8.5C12 9 12 9.5 12 10C12.4 10.9 13.6 11.1 14 12C14.4 12 14.8 12 15.2 12C15.7 12 16.2 12.2 16.6 12.6C17 13.5 18.1 13.6 18.5 14.5",
			filled: false,
		},
	],
};
pub(crate) const SHOPPING_BAG: Glyph = Glyph {
	name: "shopping-bag",
	strokes: &[
		Stroke {
			path: "M16 10C15.7 11.9 14.5 14.3 12 14C10.1 13.7 7.7 12.5 8 10M3.1 6C9 6.7 15 5.3 20.9 6",
			filled: false,
		},
		Stroke {
			path: "M3.4 5.5C3.1 5.8 3 6.2 3 6.7C2.3 11.1 3.7 15.6 3 20C2.8 21.3 4.1 21.8 5 22C9.7 22.7 14.3 21.3 19 22C20.3 22.2 20.8 20.9 21 20C21.7 15.6 20.3 11.1 21 6.7C21 6.2 20.9 5.8 20.6 5.5C20.3 4.3 18.9 3.9 18.6 2.8C18.2 2.3 17.6 2 17 2C13.7 1.3 10.3 2.7 7 2C6.4 2 5.8 2.3 5.4 2.8C4.4 3.4 4.4 4.8 3.4 5.5Z",
			filled: false,
		},
	],
};

pub(crate) const DELETE: Glyph = Glyph {
	name: "delete",
	strokes: &[
		Stroke {
			path: "M10 5C9.5 5 9 5.2 8.7 5.5C6.1 6.9 4.9 9.9 2.3 11.3C2.1 11.4 2 11.7 2 12C2 12.3 2.1 12.6 2.3 12.7C4 15.2 7 16 8.7 18.5C9 18.8 9.5 19 10 19C13.3 19.7 16.7 18.3 20 19C21.3 19.2 21.8 17.9 22 17C22.7 13.7 21.3 10.3 22 7C22.2 5.7 20.9 5.2 20 5C16.7 4.3 13.3 5.7 10 5ZM12 9C13.5 11.5 16.5 12.5 18 15M18 9C15.5 10.5 14.5 13.5 12 15",
			filled: false,
		},
	],
};

pub(crate) const CREDIT_CARD: Glyph = Glyph {
	name: "credit-card",
	strokes: &[
		Stroke {
			path: "M4 5C9.3 5.7 14.7 4.3 20 5C20.9 5.2 22.2 5.7 22 7C21.3 10.3 22.7 13.7 22 17C21.8 17.9 21.3 19.2 20 19C14.7 18.3 9.3 19.7 4 19C3.1 18.8 1.8 18.3 2 17C2.7 13.7 1.3 10.3 2 7C2.2 6.1 2.7 4.8 4 5Z",
			filled: false,
		},
		Stroke {
			path: "M2 10C8.7 10.7 15.3 9.3 22 10M6 14C6.7 14.3 7.3 13.8 8 14",
			filled: false,
		},
	],
};
pub(crate) const PIGGY_BANK: Glyph = Glyph {
	name: "piggy-bank",
	strokes: &[
		Stroke {
			path: "M11 17C12 17.4 13 16.6 14 17C13.8 17.7 14.3 18.3 14 19C14 19.6 14.4 20 15 20C15.7 20.3 16.3 19.8 17 20C17.6 20 18 19.6 18 19C18.4 18 17.6 17 18 16C19.1 15.9 19.5 14.8 20 14C20.333 14 20.667 14 21 14C21.6 14 22 13.6 22 13C22.3 12.3 21.8 11.7 22 11C22 10.4 21.6 10 21 10C20.667 10 20.333 10 20 10C20.3 8.3 18.9 7.1 18 6C18.4 5 17.6 4 18 3C16.6 2.7 15.7 3.9 14.8 4.6C14.7 4.733 14.6 4.867 14.5 5C13.3 4.6 12.2 5.4 11 5C7.4 4.7 5.3 8 5 11C5 11.333 5 11.667 5 12C4.7 13.7 6.1 14.9 7 16C6.6 17 7.4 18 7 19C7 19.6 7.4 20 8 20C8.7 20.3 9.3 19.8 10 20C10.6 20 11 19.6 11 19C11.3 18.3 10.8 17.7 11 17ZM16 10C16 10 16 10 16 10M2 8C2 8.333 2 8.667 2 9C1.8 10.3 3.1 10.8 4 11C4.333 11 4.667 11 5 11",
			filled: false,
		},
	],
};
pub(crate) const BANKNOTE: Glyph = Glyph {
	name: "banknote",
	strokes: &[
		Stroke {
			path: "M4 6C9.3 6.7 14.7 5.3 20 6C20.9 6.2 22.2 6.7 22 8C21.3 10.7 22.7 13.3 22 16C21.8 16.9 21.3 18.2 20 18C14.7 17.3 9.3 18.7 4 18C3.1 17.8 1.8 17.3 2 16C2.7 13.3 1.3 10.7 2 8C2.2 7.1 2.7 5.8 4 6Z",
			filled: false,
		},
		Stroke {
			path: "M10 12C9.8 13.3 11.1 13.8 12 14C13.3 14.2 13.8 12.9 14 12C14.2 10.7 12.9 10.2 12 10C10.7 9.8 10.2 11.1 10 12Z",
			filled: false,
		},
		Stroke {
			path: "M6 12C6 12 6 12 6 12M18 12C18 12 18 12 18 12",
			filled: false,
		},
	],
};

pub(crate) const LAYOUT_DASHBOARD: Glyph = Glyph {
	name: "layout-dashboard",
	strokes: &[
		Stroke {
			path: "M4 3C5.45 3.3 7.9 2.7 9 3C9.6 3 10 3.4 10 4C10.3 6.15 9.7 9.3 10 11C10 11.6 9.6 12 9 12C7.9 12.3 5.45 11.8 4 12C3.4 12 3 11.6 3 11C2.8 9.3 3.3 6.15 3 4C3 3.4 3.4 3 4 3Z",
			filled: false,
		},
		Stroke {
			path: "M15 3C16.45 3.2 18.9 2.7 20 3C20.6 3 21 3.4 21 4C20.7 4.75 20.8 6.5 21 7C21 7.6 20.6 8 20 8C18.9 8.3 16.45 7.7 15 8C14.4 8 14 7.6 14 7C13.7 6.5 13.7 4.75 14 4C14 3.4 14.4 3 15 3Z",
			filled: false,
		},
		Stroke {
			path: "M15 12C16.45 11.8 18.9 11.8 20 12C20.6 12 21 12.4 21 13C21.3 15.15 21.2 18.3 21 20C21 20.6 20.6 21 20 21C18.9 21.2 16.45 20.7 15 21C14.4 21 14 20.6 14 20C13.7 18.3 14.3 15.15 14 13C14 12.4 14.4 12 15 12Z",
			filled: false,
		},
		Stroke {
			path: "M4 16C5.45 16.3 7.9 15.9 9 16C9.6 16 10 16.4 10 17C9.8 17.75 9.7 19.5 10 20C10 20.6 9.6 21 9 21C7.9 21.1 5.45 20.7 4 21C3.4 21 3 20.6 3 20C2.7 19.5 2.8 17.75 3 17C3 16.4 3.4 16 4 16Z",
			filled: false,
		},
	],
};

pub(crate) const TROPHY: Glyph = Glyph {
	name: "trophy",
	strokes: &[
		Stroke {
			path: "M10 14.7C9.7 15.4 10.3 16.2 10 17C10 17.6 9.6 18 9 18C7.7 17.8 7.2 19.1 7 20C6.8 20.7 7.3 21.3 7 22M14 14.7C13.7 15.4 14.3 16.2 14 17C14 17.6 14.4 18 15 18C15.9 18.2 17.2 18.7 17 20C16.8 20.7 17.3 21.3 17 22M17.9 10C18.433 10 18.967 10 19.5 10C21.1 10.2 21.8 8.7 22 7.5C22.3 6.7 21.7 5.8 22 5C22 4.4 21.6 4 21 4C20 3.6 19 4.4 18 4M4 22C9.3 22.7 14.7 21.3 20 22",
			filled: false,
		},
		Stroke {
			path: "M6 9C5.7 12.6 9 14.7 12 15C15.6 15.3 17.7 12 18 9C18.7 7 17.3 5 18 3C18 2.4 17.6 2 17 2C13.7 1.3 10.3 2.7 7 2C6.4 2 6 2.4 6 3C5.3 5 6.7 7 6 9Z",
			filled: false,
		},
		Stroke {
			path: "M6.1 10C5.567 10 5.033 10 4.5 10C3.3 9.8 1.8 9.1 2 7.5C2.3 6.7 1.7 5.8 2 5C2 4.4 2.4 4 3 4C4 4.4 5 3.6 6 4",
			filled: false,
		},
	],
};

pub(crate) const HOUSE_HEART: Glyph = Glyph {
	name: "house-heart",
	strokes: &[
		Stroke {
			path: "M8.6 13.8C8.2 13.2 7.7 12.4 8.1 11.6C8.5 10.9 8.9 10 9.8 10C10.6 10.1 11.6 10 12 10.8C12.6 10.4 13.3 9.7 14.2 10C14.8 10.3 15.8 10.6 15.9 11.6C16 12.3 16.1 13.2 15.4 13.8C14.1 14.4 14 16 12.8 16.7C12.6 16.9 12.3 17 12 17C11.7 17 11.4 16.9 11.2 16.7C10.7 15.4 9.1 15.1 8.6 13.8Z",
			filled: false,
		},
		Stroke {
			path: "M3 10C3 9.4 3.3 8.9 3.7 8.5C6.5 7 7.9 3.9 10.7 2.5C11.5 2.1 12.5 1.6 13.3 2.5C15.2 5 18.4 5.9 20.3 8.5C20.7 8.9 21 9.4 21 10C20.3 13 21.7 16 21 19C20.8 19.9 20.3 21.2 19 21C14.3 20.3 9.7 21.7 5 21C4.1 20.8 2.8 20.3 3 19C3.7 16 2.3 13 3 10Z",
			filled: false,
		},
	],
};
