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
  Breadcrumb,
  Button,
  ButtonGroup,
  Card,
  Checkbox,
  Cluster,
  DeleteGlyph,
  EmptyState,
  FileGlyph,
  InlineError,
  Link,
  MoreGlyph,
  NumberField,
  Pagination,
  PlusGlyph,
  ProgressBar,
  RadioGroup,
  RadioGroupItem,
  SearchField,
  SegmentedChoice,
  SelectField,
  Separator,
  Shortcut,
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
        icon={FileGlyph}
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
