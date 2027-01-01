// Generated once from ms-odrawxml-22.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)]
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::slides::model::color::Color;
#[allow(unused_imports)]
use crate::slides::model::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::slides::model::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::slides::model::text::TextBody;

token_enum!(
    ExtensionDropModeValue {
        Never = "never",
        OnModelChange = "onModelChange",
        OnDataChange = "onDataChange",
        Always = "always",
    }
);

token_enum!(
    FormulaDirectionValue {
        Col = "col",
        Row = "row",
    }
);

token_enum!(
    StringDimensionTypeValue {
        Cat = "cat",
        ColorStr = "colorStr",
        EntityId = "entityId",
    }
);

token_enum!(
    NumericDimensionTypeValue {
        Val = "val",
        X = "x",
        Y = "y",
        Size = "size",
        ColorVal = "colorVal",
    }
);

token_enum!(
    SidePosValue {
        L = "l",
        T = "t",
        R = "r",
        B = "b",
    }
);

token_enum!(
    PosAlignValue {
        Min = "min",
        Ctr = "ctr",
        Max = "max",
    }
);

token_enum!(
    AxisUnitValue {
        Hundreds = "hundreds",
        Thousands = "thousands",
        TenThousands = "tenThousands",
        HundredThousands = "hundredThousands",
        Millions = "millions",
        TenMillions = "tenMillions",
        HundredMillions = "hundredMillions",
        Billions = "billions",
        Trillions = "trillions",
        Percentage = "percentage",
    }
);

token_enum!(
    TickMarksTypeValue {
        In = "in",
        Out = "out",
        Cross = "cross",
        None = "none",
    }
);

token_enum!(
    SeriesLayoutValue {
        BoxWhisker = "boxWhisker",
        ClusteredColumn = "clusteredColumn",
        Funnel = "funnel",
        ParetoLine = "paretoLine",
        RegionMap = "regionMap",
        Sunburst = "sunburst",
        Treemap = "treemap",
        Waterfall = "waterfall",
    }
);

token_enum!(
    ParentLabelLayoutValue {
        None = "none",
        Banner = "banner",
        Overlapping = "overlapping",
    }
);

token_enum!(
    RegionLabelLayoutValue {
        None = "none",
        BestFitOnly = "bestFitOnly",
        ShowAll = "showAll",
    }
);

token_enum!(
    IntervalClosedSideValue {
        L = "l",
        R = "r",
    }
);

token_enum!(
    EntityTypeValue {
        Address = "Address",
        AdminDistrict = "AdminDistrict",
        AdminDistrict2 = "AdminDistrict2",
        AdminDistrict3 = "AdminDistrict3",
        Continent = "Continent",
        CountryRegion = "CountryRegion",
        Locality = "Locality",
        Ocean = "Ocean",
        Planet = "Planet",
        PostalCode = "PostalCode",
        Region = "Region",
        Unsupported = "Unsupported",
    }
);

token_enum!(
    GeoProjectionTypeValue {
        Mercator = "mercator",
        Miller = "miller",
        Robinson = "robinson",
        Albers = "albers",
    }
);

token_enum!(
    GeoMappingLevelValue {
        DataOnly = "dataOnly",
        PostalCode = "postalCode",
        County = "county",
        State = "state",
        CountryRegion = "countryRegion",
        CountryRegionList = "countryRegionList",
        World = "world",
    }
);

token_enum!(
    QuartileMethodValue {
        Inclusive = "inclusive",
        Exclusive = "exclusive",
    }
);

token_enum!(
    DataLabelPosValue {
        BestFit = "bestFit",
        B = "b",
        Ctr = "ctr",
        InBase = "inBase",
        InEnd = "inEnd",
        L = "l",
        OutEnd = "outEnd",
        R = "r",
        T = "t",
    }
);

token_enum!(
    ArtifactTypeValue {
        Html = "html",
    }
);

token_enum!(
    PageOrientationValue {
        Default = "default",
        Portrait = "portrait",
        Landscape = "landscape",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    pub uri: Option<String>,
    pub items: Vec<ExtItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionList {
    pub ext: Vec<Extension>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumberFormat {
    pub format_code: Option<String>,
    pub source_linked: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColors {
    pub min_color: Option<Retained>,
    pub mid_color: Option<Retained>,
    pub max_color: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalData {
    pub id: Option<String>,
    pub auto_update: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Formula {
    pub dir: Option<FormulaDirectionValue>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataId {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringValue {
    pub idx: Option<u32>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringLevel {
    pub pt_count: Option<u32>,
    pub name: Option<String>,
    pub pt: Vec<StringValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringDimension {
    pub type_: Option<StringDimensionTypeValue>,
    pub f: Option<Box<Formula>>,
    pub nf: Option<Box<Formula>>,
    pub lvl: Vec<StringLevel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericValue {
    pub idx: Option<u32>,
    pub value: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericLevel {
    pub pt_count: Option<u32>,
    pub format_code: Option<String>,
    pub name: Option<String>,
    pub pt: Vec<NumericValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericDimension {
    pub type_: Option<NumericDimensionTypeValue>,
    pub f: Option<Box<Formula>>,
    pub nf: Option<Box<Formula>>,
    pub lvl: Vec<NumericLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataChoice {
    NumDim(Box<NumericDimension>),
    StrDim(Box<StringDimension>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Data {
    pub id: Option<u32>,
    pub choice: Vec<DataChoice>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartData {
    pub external_data: Option<Box<ExternalData>>,
    pub data: Vec<Data>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextData {
    pub f: Option<Box<Formula>>,
    pub v: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    pub tx_data: Option<Box<TextData>>,
    pub rich: Option<Box<TextBody>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offset {
    pub top: Option<Float64>,
    pub left: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartTitle {
    pub pos: Option<SidePosValue>,
    pub align: Option<PosAlignValue>,
    pub overlay: Option<bool>,
    pub tx: Option<Box<Text>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub offset: Option<Box<Offset>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryAxisScaling {
    pub gap_width: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueAxisScaling {
    pub max: Option<String>,
    pub min: Option<String>,
    pub major_unit: Option<String>,
    pub minor_unit: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisTitle {
    pub tx: Option<Box<Text>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub offset: Option<Box<Offset>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnitsLabel {
    pub tx: Option<Box<Text>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnits {
    pub unit: Option<AxisUnitValue>,
    pub units_label: Option<Box<AxisUnitsLabel>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gridlines {
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickMarks {
    pub type_: Option<TickMarksTypeValue>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickLabels {
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Axis {
    pub id: Option<u32>,
    pub hidden: Option<bool>,
    pub cat_scaling: Option<Box<CategoryAxisScaling>>,
    pub val_scaling: Option<Box<ValueAxisScaling>>,
    pub title: Option<Box<AxisTitle>>,
    pub units: Option<Box<AxisUnits>>,
    pub major_gridlines: Option<Box<Gridlines>>,
    pub minor_gridlines: Option<Box<Gridlines>>,
    pub major_tick_marks: Option<Box<TickMarks>>,
    pub minor_tick_marks: Option<Box<TickMarks>>,
    pub tick_labels: Option<Box<TickLabels>>,
    pub num_fmt: Option<Box<NumberFormat>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParentLabelLayout {
    pub val: Option<ParentLabelLayoutValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegionLabelLayout {
    pub val: Option<RegionLabelLayoutValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesElementVisibilities {
    pub connector_lines: Option<bool>,
    pub mean_line: Option<bool>,
    pub mean_marker: Option<bool>,
    pub nonoutliers: Option<bool>,
    pub outliers: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aggregation {
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binning {
    pub interval_closed: Option<IntervalClosedSideValue>,
    pub underflow: Option<String>,
    pub overflow: Option<String>,
    pub bin_size: Option<Float64>,
    pub bin_count: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQuery {
    pub country_region: Option<String>,
    pub admin_district1: Option<String>,
    pub admin_district2: Option<String>,
    pub postal_code: Option<String>,
    pub entity_type: Option<EntityTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Address {
    pub address1: Option<String>,
    pub country_region: Option<String>,
    pub admin_district1: Option<String>,
    pub admin_district2: Option<String>,
    pub postal_code: Option<String>,
    pub locality: Option<String>,
    pub iso_country_code: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocation {
    pub latitude: Option<Float64>,
    pub longitude: Option<Float64>,
    pub entity_name: Option<String>,
    pub entity_type: Option<EntityTypeValue>,
    pub address: Option<Box<Address>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocations {
    pub geo_location: Option<Box<GeoLocation>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQueryResult {
    pub geo_location_query: Option<Box<GeoLocationQuery>>,
    pub geo_locations: Option<Box<GeoLocations>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQueryResults {
    pub geo_location_query_result: Vec<GeoLocationQueryResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoPolygon {
    pub polygon_id: Option<String>,
    pub num_points: Option<i64>,
    pub pca_rings: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoPolygons {
    pub geo_polygon: Vec<GeoPolygon>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copyrights {
    pub copyright: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoData {
    pub entity_name: Option<String>,
    pub entity_id: Option<String>,
    pub east: Option<Float64>,
    pub west: Option<Float64>,
    pub north: Option<Float64>,
    pub south: Option<Float64>,
    pub geo_polygons: Option<Box<GeoPolygons>>,
    pub copyrights: Option<Box<Copyrights>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQuery {
    pub entity_type: Option<EntityTypeValue>,
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQueryResult {
    pub geo_data_entity_query: Option<Box<GeoDataEntityQuery>>,
    pub geo_data: Option<Box<GeoData>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQueryResults {
    pub geo_data_entity_query_result: Vec<GeoDataEntityQueryResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointQuery {
    pub entity_type: Option<EntityTypeValue>,
    pub latitude: Option<Float64>,
    pub longitude: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQuery {
    pub entity_type: Option<EntityTypeValue>,
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQueryResult {
    pub geo_data_point_query: Option<Box<GeoDataPointQuery>>,
    pub geo_data_point_to_entity_query: Option<Box<GeoDataPointToEntityQuery>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQueryResults {
    pub geo_data_point_to_entity_query_result: Vec<GeoDataPointToEntityQueryResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildTypes {
    pub entity_type: Vec<EntityTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQuery {
    pub entity_id: Option<String>,
    pub geo_child_types: Option<Box<GeoChildTypes>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoHierarchyEntity {
    pub entity_name: Option<String>,
    pub entity_id: Option<String>,
    pub entity_type: Option<EntityTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntities {
    pub geo_hierarchy_entity: Vec<GeoHierarchyEntity>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQueryResult {
    pub geo_child_entities_query: Option<Box<GeoChildEntitiesQuery>>,
    pub geo_child_entities: Option<Box<GeoChildEntities>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQueryResults {
    pub geo_child_entities_query_result: Vec<GeoChildEntitiesQueryResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQuery {
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoEntity {
    pub entity_name: Option<String>,
    pub entity_type: Option<EntityTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntity {
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQueryResult {
    pub geo_parent_entities_query: Option<Box<GeoParentEntitiesQuery>>,
    pub geo_entity: Option<Box<GeoEntity>>,
    pub geo_parent_entity: Option<Box<GeoParentEntity>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQueryResults {
    pub geo_parent_entities_query_result: Vec<GeoParentEntitiesQueryResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clear {
    pub geo_location_query_results: Option<Box<GeoLocationQueryResults>>,
    pub geo_data_entity_query_results: Option<Box<GeoDataEntityQueryResults>>,
    pub geo_data_point_to_entity_query_results: Option<Box<GeoDataPointToEntityQueryResults>>,
    pub geo_child_entities_query_results: Option<Box<GeoChildEntitiesQueryResults>>,
    pub geo_parent_entities_query_results: Option<Box<GeoParentEntitiesQueryResults>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeoCacheChoice {
    Binary(String),
    Clear(Box<Clear>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoCache {
    pub provider: Option<String>,
    pub choice: Vec<GeoCacheChoice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geography {
    pub projection_type: Option<GeoProjectionTypeValue>,
    pub viewed_region_type: Option<GeoMappingLevelValue>,
    pub culture_language: Option<String>,
    pub culture_region: Option<String>,
    pub attribution: Option<String>,
    pub geo_cache: Option<Box<GeoCache>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistics {
    pub quartile_method: Option<QuartileMethodValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubtotalIndex {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Subtotals {
    pub idx: Vec<SubtotalIndex>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesLayoutProperties {
    pub parent_label_layout: Option<Box<ParentLabelLayout>>,
    pub region_label_layout: Option<Box<RegionLabelLayout>>,
    pub visibility: Option<Box<SeriesElementVisibilities>>,
    pub aggregation: Option<Box<Aggregation>>,
    pub binning: Option<Box<Binning>>,
    pub geography: Option<Box<Geography>>,
    pub statistics: Option<Box<Statistics>>,
    pub subtotals: Option<Box<Subtotals>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataPoint {
    pub idx: Option<u32>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtremeValueColorPosition {
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumberColorPosition {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PercentageColorPosition {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorEndPosition {
    pub extreme_value: Option<Box<ExtremeValueColorPosition>>,
    pub number: Option<Box<NumberColorPosition>>,
    pub percent: Option<Box<PercentageColorPosition>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorMiddlePosition {
    pub number: Option<Box<NumberColorPosition>>,
    pub percent: Option<Box<PercentageColorPosition>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorPositions {
    pub count: Option<i32>,
    pub min: Option<Box<ValueColorEndPosition>>,
    pub mid: Option<Box<ValueColorMiddlePosition>>,
    pub max: Option<Box<ValueColorEndPosition>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelVisibilities {
    pub series_name: Option<bool>,
    pub category_name: Option<bool>,
    pub value: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabel {
    pub idx: Option<u32>,
    pub pos: Option<DataLabelPosValue>,
    pub num_fmt: Option<Box<NumberFormat>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub visibility: Option<Box<DataLabelVisibilities>>,
    pub separator: Option<String>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelHidden {
    pub idx: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabels {
    pub pos: Option<DataLabelPosValue>,
    pub num_fmt: Option<Box<NumberFormat>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub visibility: Option<Box<DataLabelVisibilities>>,
    pub separator: Option<String>,
    pub data_label: Vec<DataLabel>,
    pub data_label_hidden: Vec<DataLabelHidden>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Series {
    pub layout_id: Option<SeriesLayoutValue>,
    pub hidden: Option<bool>,
    pub owner_idx: Option<u32>,
    pub unique_id: Option<String>,
    pub format_idx: Option<u32>,
    pub tx: Option<Box<Text>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub value_colors: Option<Box<ValueColors>>,
    pub value_color_positions: Option<Box<ValueColorPositions>>,
    pub data_pt: Vec<DataPoint>,
    pub data_labels: Option<Box<DataLabels>>,
    pub data_id: Option<Box<DataId>>,
    pub layout_pr: Option<Box<SeriesLayoutProperties>>,
    pub axis_id: Vec<u32>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Legend {
    pub pos: Option<SidePosValue>,
    pub align: Option<PosAlignValue>,
    pub overlay: Option<bool>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub offset: Option<Box<Offset>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotSurface {
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotAreaRegion {
    pub plot_surface: Option<Box<PlotSurface>>,
    pub series: Vec<Series>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotArea {
    pub plot_area_region: Option<Box<PlotAreaRegion>>,
    pub axis: Vec<Axis>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chart {
    pub title: Option<Box<ChartTitle>>,
    pub plot_area: Option<Box<PlotArea>>,
    pub legend: Option<Box<Legend>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binding {
    pub name: Option<String>,
    pub id: Option<u32>,
    pub type_: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    pub binding: Vec<Binding>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Artifact {
    pub source: Option<String>,
    pub name: Option<String>,
    pub type_: Option<ArtifactTypeValue>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Artifacts {
    pub artifact: Vec<Artifact>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dashboard {
    pub entrypoint: Option<String>,
    pub bindings: Option<Box<Bindings>>,
    pub artifacts: Option<Box<Artifacts>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatOverride {
    pub idx: Option<u32>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatOverrides {
    pub fmt_ovr: Vec<FormatOverride>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub align_with_margins: Option<bool>,
    pub different_odd_even: Option<bool>,
    pub different_first: Option<bool>,
    pub odd_header: Option<String>,
    pub odd_footer: Option<String>,
    pub even_header: Option<String>,
    pub even_footer: Option<String>,
    pub first_header: Option<String>,
    pub first_footer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMargins {
    pub l: Option<Float64>,
    pub r: Option<Float64>,
    pub t: Option<Float64>,
    pub b: Option<Float64>,
    pub header: Option<Float64>,
    pub footer: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSetup {
    pub paper_size: Option<u32>,
    pub first_page_number: Option<u32>,
    pub orientation: Option<PageOrientationValue>,
    pub black_and_white: Option<bool>,
    pub draft: Option<bool>,
    pub use_first_page_number: Option<bool>,
    pub horizontal_dpi: Option<i32>,
    pub vertical_dpi: Option<i32>,
    pub copies: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintSettings {
    pub header_footer: Option<Box<HeaderFooter>>,
    pub page_margins: Option<Box<PageMargins>>,
    pub page_setup: Option<Box<PageSetup>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartSpace {
    pub version: Option<String>,
    pub feature_list: Option<String>,
    pub fallback_img: Option<String>,
    pub chart_data: Option<Box<ChartData>>,
    pub chart: Option<Box<Chart>>,
    pub dashboard: Option<Box<Dashboard>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub clr_map_ovr: Option<Retained>,
    pub fmt_ovrs: Option<Box<FormatOverrides>>,
    pub print_settings: Option<Box<PrintSettings>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}
