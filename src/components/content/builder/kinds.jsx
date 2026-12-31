import {
  ArticleIcon,
  AtIcon,
  BracketsCurlyIcon,
  CalendarBlankIcon,
  CheckSquareIcon,
  CircleDashedIcon,
  ClockIcon,
  CoinsIcon,
  HashIcon,
  ImageIcon,
  LinkSimpleIcon,
  ListChecksIcon,
  MinusCircleIcon,
  PencilSimpleIcon,
  PlusIcon,
  PuzzlePieceIcon,
  RowsIcon,
  SignpostIcon,
  SwapIcon,
  TextAlignLeftIcon,
  TextTIcon,
  TreeStructureIcon,
} from "@phosphor-icons/react/ssr";

import { cn } from "@/lib/cn";

// Each one shows what the field holds: letters, lines, a signpost for an address, coins for exact amounts.
const ICONS = {
  text: TextTIcon,
  long_text: TextAlignLeftIcon,
  rich_text: ArticleIcon,
  slug: SignpostIcon,
  email: AtIcon,
  link: LinkSimpleIcon,
  number: HashIcon,
  decimal: CoinsIcon,
  yes_no: CheckSquareIcon,
  date: CalendarBlankIcon,
  date_time: ClockIcon,
  choice: ListChecksIcon,
  media: ImageIcon,
  reference: TreeStructureIcon,
  component: PuzzlePieceIcon,
  blocks: RowsIcon,
  json: BracketsCurlyIcon,
};

export function KindIcon({ kind, className }) {
  const Icon = ICONS[kind] ?? CircleDashedIcon;
  return <Icon size={16} aria-hidden="true" className={cn("shrink-0 text-muted", className)} />;
}

const MARKS = {
  new: [PlusIcon, "New"],
  kind_changed: [SwapIcon, "Kind changed"],
  renamed: [PencilSimpleIcon, "Renamed"],
  changed: [PencilSimpleIcon, "Changed"],
  retired: [MinusCircleIcon, "Retired in this draft"],
  restored: [PlusIcon, "Brought back"],
};

/** What a draft does to a field. The words say it, and the icon only helps to find it. */
export function Mark({ mark, className }) {
  if (!mark) return null;
  const [Icon, words] = MARKS[mark];
  return (
    <span className={cn("inline-flex items-center gap-2 text-sm", className)}>
      <Icon size={16} aria-hidden="true" className="shrink-0 text-muted" />
      {words}
    </span>
  );
}
