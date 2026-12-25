// The ui-components side of the pixel parity cases: each draws the layout that
// labs/src/parity.rs draws with rusty-components, under the same name. The runner bundles this
// file against a ui-components checkout (`@ui` is its src/index.ts) and opens
// page.html?case=<id>&theme=light|dark&flavor=reference|shadcn.

import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import {
  AdjustmentsGlyph,
  ArrowRightGlyph,
  Avatar,
  Badge,
  Banner,
  BarChart,
  Breadcrumb,
  Button,
  ButtonGroup,
  CalendarHeatmap,
  type CalendarHeatmapDay,
  Card,
  Checkbox,
  Cluster,
  DeleteGlyph,
  DocumentGlyph,
  DonutChart,
  EmptyState,
  InlineError,
  LineChart,
  Link,
  MoreGlyph,
  NumberField,
  Pagination,
  PlusGlyph,
  ProgressBar,
  RadioGroup,
  RadioGroupItem,
  ScatterChart,
  SearchField,
  SegmentedChoice,
  SelectField,
  Separator,
  Shortcut,
  Sparkline,
  Stack,
  Switch,
  Tabs,
  TabsList,
  TabsTrigger,
  TextField,
  UiProvider,
} from '@ui';

const tones = ['neutral', 'info', 'success', 'warning', 'danger'] as const;
const sizes = ['xs', 'sm', 'md', 'lg'] as const;
const views = [
  { id: 0, label: 'List' },
  { id: 1, label: 'Board' },
  { id: 2, label: 'Calendar' },
];

function Row({ children }: { children: ReactNode }) {
  return <Cluster space="md">{children}</Cluster>;
}

function Column({ children }: { children: ReactNode }) {
  return <Stack space="md">{children}</Stack>;
}


// The chart cases' data, as the chart labs use it.
const quarters = ['Q1', 'Q2', 'Q3', 'Q4'];
const crates = [
  { id: 'apples', label: 'Apples', values: [42, 55, 61, 48] },
  { id: 'pears', label: 'Pears', values: [24, 31, 28, 35] },
  { id: 'plums', label: 'Plums', values: [12, 18, 26, 15] },
];
const sprintDays = [
  '2026-03-02',
  '2026-03-03',
  '2026-03-04',
  '2026-03-05',
  '2026-03-06',
  '2026-03-09',
  '2026-03-10',
  '2026-03-11',
  '2026-03-12',
  '2026-03-13',
];
const remaining = [40, 38, 35, 35, 30, Number.NaN, 24, 19, 14, 9];
const week = [4, 9, 7, 12, 18, 11, 15];

/** Daily counts over a quarter from `first`, as the heatmap lab draws them. */
function quarterDays(first: string, length: number, seed: number): CalendarHeatmapDay[] {
  const start = Date.parse(`${first}T00:00:00Z`);
  const days: CalendarHeatmapDay[] = [];
  for (let offset = 0; offset < length; offset += 1) {
    if (offset % 23 === 22) continue;
    const day = new Date(start + offset * 86_400_000);
    const base = day.getUTCDay() === 0 || day.getUTCDay() === 6 ? 1 : 6;
    const value = offset % 17 === 16 ? null : base + ((offset * 7 + seed) % 11);
    days.push({ date: day.toISOString().slice(0, 10), value: offset === 40 ? 48 : value });
  }
  return days;
}

function Box({ width, children }: { width: number; children: ReactNode }) {
  return <div style={{ width }}>{children}</div>;
}

const cases: Record<string, () => ReactNode> = {
  'button-variants': () => (
    <Row>
      {(
        [
          'primary',
          'secondary',
          'outline',
          'tertiary',
          'destructive',
          'ghost',
          'accent',
          'chip',
          'link',
        ] as const
      ).map((variant) => (
        <Button key={variant} variant={variant}>
          {variant}
        </Button>
      ))}
    </Row>
  ),
  'button-sizes': () => (
    <Column>
      {(['secondary', 'primary'] as const).map((variant) => (
        <Row key={variant}>
          {sizes.map((size) => (
            <Button key={size} variant={variant} size={size} startIcon={PlusGlyph}>
              {`Size ${size}`}
            </Button>
          ))}
        </Row>
      ))}
    </Column>
  ),
  'button-icons': () => (
    <Row>
      {sizes.map((size) => (
        <Button key={size} icon={AdjustmentsGlyph} label="Settings" size={size} />
      ))}
      {sizes.map((size) => (
        <Button
          key={`ghost-${size}`}
          icon={MoreGlyph}
          label="More actions"
          variant="ghost"
          size={size}
        />
      ))}
    </Row>
  ),
  'button-disabled': () => (
    <Row>
      <Button isDisabled>Disabled</Button>
      <Button variant="primary" isDisabled>
        Disabled primary
      </Button>
      <Button endIcon={ArrowRightGlyph}>Next</Button>
      <Button variant="destructive" startIcon={DeleteGlyph}>
        Delete
      </Button>
    </Row>
  ),
  'button-group': () => (
    <ButtonGroup aria-label="Range" attached>
      <Button>Day</Button>
      <Button>Week</Button>
      <Button>Month</Button>
    </ButtonGroup>
  ),
  'badge-tones': () => (
    <Row>
      {tones.map((tone) => (
        <Badge key={tone} tone={tone} variant="subtle">
          {tone}
        </Badge>
      ))}
    </Row>
  ),
  'badge-solid': () => (
    <Row>
      {tones.map((tone) => (
        <Badge key={tone} tone={tone} variant="solid">
          {tone}
        </Badge>
      ))}
    </Row>
  ),
  'badge-counts': () => (
    <Row>
      {(['sm', 'md', 'lg'] as const).map((size) => (
        <Badge key={size} count={3} size={size} />
      ))}
      <Badge count={12} variant="solid" tone="danger" />
      <Badge count={240} max={99} />
    </Row>
  ),
  'checkbox-states': () => (
    <Row>
      <Checkbox>Unchecked</Checkbox>
      <Checkbox defaultSelected>Checked</Checkbox>
      <Checkbox isIndeterminate>Mixed</Checkbox>
      <Checkbox isInvalid>Invalid</Checkbox>
      <Checkbox isDisabled>Disabled</Checkbox>
    </Row>
  ),
  'radio-column': () => (
    <RadioGroup label="Notify" defaultValue="1">
      <RadioGroupItem value="0">Every change</RadioGroupItem>
      <RadioGroupItem value="1">Daily digest</RadioGroupItem>
      <RadioGroupItem value="2">Never</RadioGroupItem>
    </RadioGroup>
  ),
  'switch-sizes': () => (
    <Row>
      {sizes.map((size, index) => (
        <Switch key={size} size={size} defaultSelected={index % 2 === 0}>
          {`Size ${size}`}
        </Switch>
      ))}
    </Row>
  ),
  'segmented-sizes': () => (
    <Column>
      {sizes.map((size) => (
        <div key={size}>
          <SegmentedChoice aria-label="View" options={views} defaultValue={0} size={size} />
        </div>
      ))}
    </Column>
  ),
  tabs: () => (
    <Tabs defaultSelectedKey="overview">
      <TabsList aria-label="Sections">
        <TabsTrigger id="overview">Overview</TabsTrigger>
        <TabsTrigger id="activity">Activity</TabsTrigger>
        <TabsTrigger id="settings">Settings</TabsTrigger>
        <TabsTrigger id="members">Members</TabsTrigger>
      </TabsList>
    </Tabs>
  ),
  progress: () => (
    <div style={{ width: 320 }}>
      <Column>
        <ProgressBar label="Uploading" value={40} />
        <ProgressBar label="Complete" value={100} />
      </Column>
    </div>
  ),
  'avatar-sizes': () => (
    <Row>
      {sizes.map((size) => (
        <Avatar key={size} name="Ada Lovelace" size={size} />
      ))}
    </Row>
  ),
  'text-field': () => (
    <div style={{ width: 280 }}>
      <TextField label="Name" placeholder="Your name" description="Shown on your profile." />
    </div>
  ),
  'text-field-invalid': () => (
    <div style={{ width: 280 }}>
      <TextField label="Email" defaultValue="ada@" errorMessage="Enter a full email address." />
    </div>
  ),
  'select-field': () => (
    <div style={{ width: 280 }}>
      <SelectField
        label="Fruit"
        defaultValue="apple"
        options={[
          { id: 'apple', label: 'Apple' },
          { id: 'pear', label: 'Pear' },
        ]}
      />
    </div>
  ),
  'search-field': () => (
    <div style={{ width: 280 }}>
      <SearchField label="Search files" placeholder="Search files" />
    </div>
  ),
  'number-field': () => (
    <div style={{ width: 280 }}>
      <NumberField label="Quantity" defaultValue={12} />
    </div>
  ),
  'form-stack': () => (
    <div style={{ width: 280 }}>
      <Column>
        <TextField label="First name" defaultValue="Ada" />
        <TextField label="Last name" defaultValue="Lovelace" />
        <Row>
          <Button>Cancel</Button>
          <Button variant="primary">Save</Button>
        </Row>
      </Column>
    </div>
  ),
  'banner-tones': () => (
    <Column>
      {(['info', 'success', 'warning', 'danger'] as const).map((tone) => (
        <Banner
          key={tone}
          tone={tone}
          title="Sync resumed"
          description="Changes made offline are being uploaded."
        />
      ))}
    </Column>
  ),
  card: () => (
    <div style={{ width: 320 }}>
      <Card title="Orchard plan" description="Updated today">
        Plant the pear trees along the south wall.
      </Card>
    </div>
  ),
  'inline-error': () => (
    <Column>
      <InlineError>The name is already taken.</InlineError>
      <InlineError tone="warning">Names over 40 characters are cut in lists.</InlineError>
      <InlineError tone="success">The name is available.</InlineError>
    </Column>
  ),
  shortcut: () => (
    <Row>
      <Shortcut chord="Ctrl+K" />
      <Shortcut chord="Ctrl+Shift+P" />
      <Shortcut chord="Esc" />
    </Row>
  ),
  separator: () => (
    <div style={{ width: 320 }}>
      <Column>
        <span>Above</span>
        <Separator />
        <span>Below</span>
      </Column>
    </div>
  ),
  'empty-state': () => (
    <div style={{ width: 400 }}>
      <EmptyState
        icon={DocumentGlyph}
        title="No files yet"
        description="Upload a file to see it here."
        actions={<Button variant="primary">Upload</Button>}
      />
    </div>
  ),
  breadcrumb: () => (
    <Breadcrumb
      aria-label="Trail"
      items={[
        { id: 'home', label: 'Home', href: '#home' },
        { id: 'projects', label: 'Projects', href: '#projects' },
        { id: 'plan', label: 'Orchard plan' },
      ]}
    />
  ),
  pagination: () => <Pagination pageCount={20} defaultPage={3} />,
  link: () => (
    <Row>
      <Link href="#a" underline="hover">
        Underlined on hover
      </Link>
      <Link href="#b" underline="always">
        Always underlined
      </Link>
      <Link href="#c" variant="secondary">
        Secondary
      </Link>
      <Link href="#d" isStandalone>
        Standalone
      </Link>
    </Row>
  ),
  'chart-bar': () => (
    <Box width={480}>
      <BarChart label="Crates sold" categories={quarters} series={crates} categoryLabel="Quarter" />
    </Box>
  ),
  'chart-bar-stacked': () => (
    <Box width={480}>
      <BarChart
        label="Checks per week"
        categories={['Week 1', 'Week 2', 'Week 3', 'Week 4', 'Week 5']}
        layout="stacked"
        orientation="horizontal"
        height={200}
        showSummary
        series={[
          { id: 'passed', label: 'Passed', tone: 'success', values: [180, 192, 201, 188, 214] },
          { id: 'failed', label: 'Failed', tone: 'danger', values: [14, 9, 11, 22, 6] },
          { id: 'skipped', label: 'Skipped', tone: 'neutral', values: [6, 4, 3, 5, 2] },
        ]}
      />
    </Box>
  ),
  'chart-line': () => (
    <Box width={480}>
      <LineChart
        label="Sprint burndown"
        timeZone="UTC"
        series={[
          {
            id: 'remaining',
            label: 'Remaining',
            points: sprintDays.map((x, index) => ({ x, y: remaining[index] ?? Number.NaN })),
          },
          {
            id: 'ideal',
            label: 'Ideal',
            tone: 'neutral',
            points: [
              { x: '2026-03-02', y: 40 },
              { x: '2026-03-13', y: 0 },
            ],
          },
        ]}
      />
    </Box>
  ),
  'chart-line-area': () => (
    <Box width={480}>
      <LineChart
        label="Build minutes"
        variant="area"
        height={180}
        series={[
          {
            id: 'minutes',
            label: 'Build minutes',
            points: [6.2, 6.8, 6.1, 7.4, 9.2, 8.1, 7.3, 6.9].map((y, index) => ({
              x: 1201 + index,
              y,
            })),
          },
        ]}
      />
    </Box>
  ),
  'chart-donut': () => (
    <Box width={480}>
      <DonutChart
        label="Test results"
        segments={[
          { id: 'passed', label: 'Passed', tone: 'success', value: 214 },
          { id: 'failed', label: 'Failed', tone: 'danger', value: 6 },
          { id: 'blocked', label: 'Blocked', tone: 'warning', value: 9 },
          { id: 'skipped', label: 'Skipped', tone: 'neutral', value: 2 },
        ]}
      />
    </Box>
  ),
  'chart-scatter': () => (
    <Box width={480}>
      <ScatterChart
        label="Rainfall and yield"
        xLabel="Rain (mm)"
        yLabel="Yield (t)"
        series={[
          {
            id: 'east',
            label: 'East field',
            points: [
              { id: 'e1', x: 12, y: 3.1 },
              { id: 'e2', x: 18, y: 4.2 },
              { id: 'e3', x: 25, y: 4.8 },
              { id: 'e4', x: 31, y: 5.6 },
            ],
          },
          {
            id: 'west',
            label: 'West field',
            tone: 'info',
            points: [
              { id: 'w1', x: 14, y: 3.3 },
              { id: 'w2', x: 22, y: 3.6 },
              { id: 'w3', x: 28, y: 5.1 },
              { id: 'w4', x: 35, y: 4.9 },
            ],
          },
        ]}
      />
    </Box>
  ),
  'chart-heatmap': () => (
    <Box width={480}>
      <CalendarHeatmap
        label="Daily sign-ins"
        days={quarterDays('2028-01-01', 91, 3)}
        start="2028-01-01"
        end="2028-03-31"
        firstDayOfWeek="sun"
        maxValue={20}
      />
    </Box>
  ),
  'chart-sparkline': () => (
    <Row>
      <Sparkline aria-label="Line" values={week} />
      <Sparkline aria-label="Area" values={week} variant="area" />
      <Sparkline aria-label="Markers" values={week} markers={['min', 'max', 'last']} />
      <Sparkline aria-label="Wide" values={week} variant="area" width={200} height={40} />
    </Row>
  ),
  'chart-table': () => (
    <Box width={480}>
      <BarChart
        label="Crates sold"
        categories={quarters}
        series={crates}
        categoryLabel="Quarter"
        defaultView="table"
      />
    </Box>
  ),
};

const params = new URLSearchParams(window.location.search);
const draw = cases[params.get('case') ?? ''];
const root = document.getElementById('case');
if (root) {
  createRoot(root).render(
    <UiProvider>{draw ? draw() : <p>Unknown case</p>}</UiProvider>,
  );
}
// The runner waits for this before it takes the picture.
void document.fonts.ready.then(() =>
  requestAnimationFrame(() => {
    document.documentElement.dataset.caseReady = draw ? 'yes' : 'unknown';
  }),
);
Object.assign(window, { parityCases: Object.keys(cases) });
