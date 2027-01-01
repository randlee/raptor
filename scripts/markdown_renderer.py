"""Compose one schema-derived Markdown document and write its record file."""

import sc_compose as sc

if __package__:
    from .render_context import document_context
    from .schema_json import schemas
else:
    from render_context import document_context
    from schema_json import schemas


class ComposeError(RuntimeError):
    """sc-compose refused a request; `code` is its diagnostic code (for example `ERR_VAL_EXTRA_INPUT`)."""

    def __init__(self, error):
        super().__init__(str(error))
        self.code = error.code


def checked(value):
    """`value`, or `ComposeError` when sc-compose returned its error instead of a result."""
    if isinstance(value, sc.ScError):
        raise ComposeError(value)
    return value


def compose(root, template_path, variables, policy=None):
    """The rendered text of `template_path` under `root`, newline-terminated."""
    request = checked(
        sc.ComposeRequest.create(
            root, checked(sc.ComposeMode.file(template_path)), vars_input=variables, policy=policy
        )
    )
    return checked(sc.compose_file(request)).rendered_text.rstrip() + "\n"


def render(record, table, templates, output, definitions=None):
    definitions = definitions or schemas()
    identifier, document = document_context(record, table, definitions)
    template = definitions[table]["x-raptor-tables"][table]["template"]
    text = compose(templates.parent, f"{templates.name}/{template}.md.j2", {"document": document})
    target = output / table / f"{identifier}.md"
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text, encoding="utf-8")
