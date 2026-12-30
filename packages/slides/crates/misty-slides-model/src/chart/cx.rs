// Generated once from ms-odrawxml-22.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::color::Color;
#[allow(unused_imports)]
use crate::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::text::TextBody;

token_enum!(
    /// `cx:ST_ExtensionDropMode`.
    ExtensionDropModeValue {
        Never = "never",
        OnModelChange = "onModelChange",
        OnDataChange = "onDataChange",
        Always = "always",
    }
);

token_enum!(
    /// `cx:ST_FormulaDirection`.
    FormulaDirectionValue {
        Col = "col",
        Row = "row",
    }
);

token_enum!(
    /// `cx:ST_StringDimensionType`.
    StringDimensionTypeValue {
        Cat = "cat",
        ColorStr = "colorStr",
        EntityId = "entityId",
    }
);

token_enum!(
    /// `cx:ST_NumericDimensionType`.
    NumericDimensionTypeValue {
        Val = "val",
        X = "x",
        Y = "y",
        Size = "size",
        ColorVal = "colorVal",
    }
);

token_enum!(
    /// `cx:ST_SidePos`.
    SidePosValue {
        L = "l",
        T = "t",
        R = "r",
        B = "b",
    }
);

token_enum!(
    /// `cx:ST_PosAlign`.
    PosAlignValue {
        Min = "min",
        Ctr = "ctr",
        Max = "max",
    }
);

token_enum!(
    /// `cx:ST_AxisUnit`.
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
    /// `cx:ST_TickMarksType`.
    TickMarksTypeValue {
        In = "in",
        Out = "out",
        Cross = "cross",
        None = "none",
    }
);

token_enum!(
    /// `cx:ST_SeriesLayout`.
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
    /// `cx:ST_ParentLabelLayout`.
    ParentLabelLayoutValue {
        None = "none",
        Banner = "banner",
        Overlapping = "overlapping",
    }
);

token_enum!(
    /// `cx:ST_RegionLabelLayout`.
    RegionLabelLayoutValue {
        None = "none",
        BestFitOnly = "bestFitOnly",
        ShowAll = "showAll",
    }
);

token_enum!(
    /// `cx:ST_IntervalClosedSide`.
    IntervalClosedSideValue {
        L = "l",
        R = "r",
    }
);

token_enum!(
    /// `cx:ST_EntityType`.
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
    /// `cx:ST_GeoProjectionType`.
    GeoProjectionTypeValue {
        Mercator = "mercator",
        Miller = "miller",
        Robinson = "robinson",
        Albers = "albers",
    }
);

token_enum!(
    /// `cx:ST_GeoMappingLevel`.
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
    /// `cx:ST_QuartileMethod`.
    QuartileMethodValue {
        Inclusive = "inclusive",
        Exclusive = "exclusive",
    }
);

token_enum!(
    /// `cx:ST_DataLabelPos`.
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
    /// `cx:ST_ArtifactType`.
    ArtifactTypeValue {
        Html = "html",
    }
);

token_enum!(
    /// `cx:ST_PageOrientation`.
    PageOrientationValue {
        Default = "default",
        Portrait = "portrait",
        Landscape = "landscape",
    }
);

/// `cx:CT_Extension`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    /// `uri`.
    pub uri: Option<String>,
    /// what an extension holds.
    pub items: Vec<ExtItem>,
}

/// `cx:CT_ExtensionList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionList {
    /// `ext`.
    pub ext: Vec<Extension>,
}

/// `cx:CT_NumberFormat`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumberFormat {
    /// `formatCode`.
    pub format_code: Option<String>,
    /// `sourceLinked`.
    pub source_linked: Option<bool>,
}

/// `cx:CT_ValueColors`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColors {
    /// `minColor`.
    pub min_color: Option<Retained>,
    /// `midColor`.
    pub mid_color: Option<Retained>,
    /// `maxColor`.
    pub max_color: Option<Retained>,
}

/// `cx:CT_ExternalData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalData {
    /// `id`.
    pub id: Option<String>,
    /// `autoUpdate`.
    pub auto_update: Option<bool>,
}

/// `cx:CT_Formula`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Formula {
    /// `dir`.
    pub dir: Option<FormulaDirectionValue>,
    /// the element's text.
    pub value: Option<String>,
}

/// `cx:CT_DataId`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataId {
    /// `val`.
    pub val: Option<u32>,
}

/// `cx:CT_StringValue`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringValue {
    /// `idx`.
    pub idx: Option<u32>,
    /// the element's text.
    pub value: Option<String>,
}

/// `cx:CT_StringLevel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringLevel {
    /// `ptCount`.
    pub pt_count: Option<u32>,
    /// `name`.
    pub name: Option<String>,
    /// `pt`.
    pub pt: Vec<StringValue>,
}

/// `cx:CT_StringDimension`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringDimension {
    /// `type`.
    pub type_: Option<StringDimensionTypeValue>,
    /// `f`.
    pub f: Option<Box<Formula>>,
    /// `nf`.
    pub nf: Option<Box<Formula>>,
    /// `lvl`.
    pub lvl: Vec<StringLevel>,
}

/// `cx:CT_NumericValue`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericValue {
    /// `idx`.
    pub idx: Option<u32>,
    /// the element's text.
    pub value: Option<Float64>,
}

/// `cx:CT_NumericLevel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericLevel {
    /// `ptCount`.
    pub pt_count: Option<u32>,
    /// `formatCode`.
    pub format_code: Option<String>,
    /// `name`.
    pub name: Option<String>,
    /// `pt`.
    pub pt: Vec<NumericValue>,
}

/// `cx:CT_NumericDimension`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericDimension {
    /// `type`.
    pub type_: Option<NumericDimensionTypeValue>,
    /// `f`.
    pub f: Option<Box<Formula>>,
    /// `nf`.
    pub nf: Option<Box<Formula>>,
    /// `lvl`.
    pub lvl: Vec<NumericLevel>,
}

/// `cx:CT_Data`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataChoice {
    /// `numDim`.
    NumDim(Box<NumericDimension>),
    /// `strDim`.
    StrDim(Box<StringDimension>),
}

/// `cx:CT_Data`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Data {
    /// `id`.
    pub id: Option<u32>,
    /// the repeated choice, in the order the file has it.
    pub choice: Vec<DataChoice>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_ChartData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartData {
    /// `externalData`.
    pub external_data: Option<Box<ExternalData>>,
    /// `data`.
    pub data: Vec<Data>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_TextData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextData {
    /// `f`.
    pub f: Option<Box<Formula>>,
    /// `v`.
    pub v: Option<String>,
}

/// `cx:CT_Text`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    /// `txData`.
    pub tx_data: Option<Box<TextData>>,
    /// `rich`.
    pub rich: Option<Box<TextBody>>,
}

/// `cx:CT_Offset`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offset {
    /// `top`.
    pub top: Option<Float64>,
    /// `left`.
    pub left: Option<Float64>,
}

/// `cx:CT_ChartTitle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartTitle {
    /// `pos`.
    pub pos: Option<SidePosValue>,
    /// `align`.
    pub align: Option<PosAlignValue>,
    /// `overlay`.
    pub overlay: Option<bool>,
    /// `tx`.
    pub tx: Option<Box<Text>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `offset`.
    pub offset: Option<Box<Offset>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_CategoryAxisScaling`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryAxisScaling {
    /// `gapWidth`.
    pub gap_width: Option<String>,
}

/// `cx:CT_ValueAxisScaling`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueAxisScaling {
    /// `max`.
    pub max: Option<String>,
    /// `min`.
    pub min: Option<String>,
    /// `majorUnit`.
    pub major_unit: Option<String>,
    /// `minorUnit`.
    pub minor_unit: Option<String>,
}

/// `cx:CT_AxisTitle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisTitle {
    /// `tx`.
    pub tx: Option<Box<Text>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `offset`.
    pub offset: Option<Box<Offset>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_AxisUnitsLabel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnitsLabel {
    /// `tx`.
    pub tx: Option<Box<Text>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_AxisUnits`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnits {
    /// `unit`.
    pub unit: Option<AxisUnitValue>,
    /// `unitsLabel`.
    pub units_label: Option<Box<AxisUnitsLabel>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Gridlines`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gridlines {
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_TickMarks`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickMarks {
    /// `type`.
    pub type_: Option<TickMarksTypeValue>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_TickLabels`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickLabels {
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Axis`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Axis {
    /// `id`.
    pub id: Option<u32>,
    /// `hidden`.
    pub hidden: Option<bool>,
    /// `catScaling`.
    pub cat_scaling: Option<Box<CategoryAxisScaling>>,
    /// `valScaling`.
    pub val_scaling: Option<Box<ValueAxisScaling>>,
    /// `title`.
    pub title: Option<Box<AxisTitle>>,
    /// `units`.
    pub units: Option<Box<AxisUnits>>,
    /// `majorGridlines`.
    pub major_gridlines: Option<Box<Gridlines>>,
    /// `minorGridlines`.
    pub minor_gridlines: Option<Box<Gridlines>>,
    /// `majorTickMarks`.
    pub major_tick_marks: Option<Box<TickMarks>>,
    /// `minorTickMarks`.
    pub minor_tick_marks: Option<Box<TickMarks>>,
    /// `tickLabels`.
    pub tick_labels: Option<Box<TickLabels>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumberFormat>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_ParentLabelLayout`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParentLabelLayout {
    /// `val`.
    pub val: Option<ParentLabelLayoutValue>,
}

/// `cx:CT_RegionLabelLayout`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegionLabelLayout {
    /// `val`.
    pub val: Option<RegionLabelLayoutValue>,
}

/// `cx:CT_SeriesElementVisibilities`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesElementVisibilities {
    /// `connectorLines`.
    pub connector_lines: Option<bool>,
    /// `meanLine`.
    pub mean_line: Option<bool>,
    /// `meanMarker`.
    pub mean_marker: Option<bool>,
    /// `nonoutliers`.
    pub nonoutliers: Option<bool>,
    /// `outliers`.
    pub outliers: Option<bool>,
}

/// `cx:CT_Aggregation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aggregation {
}

/// `cx:CT_Binning`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binning {
    /// `intervalClosed`.
    pub interval_closed: Option<IntervalClosedSideValue>,
    /// `underflow`.
    pub underflow: Option<String>,
    /// `overflow`.
    pub overflow: Option<String>,
    /// `binSize`.
    pub bin_size: Option<Float64>,
    /// `binCount`.
    pub bin_count: Option<u32>,
}

/// `cx:CT_GeoLocationQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQuery {
    /// `countryRegion`.
    pub country_region: Option<String>,
    /// `adminDistrict1`.
    pub admin_district1: Option<String>,
    /// `adminDistrict2`.
    pub admin_district2: Option<String>,
    /// `postalCode`.
    pub postal_code: Option<String>,
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
}

/// `cx:CT_Address`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Address {
    /// `address1`.
    pub address1: Option<String>,
    /// `countryRegion`.
    pub country_region: Option<String>,
    /// `adminDistrict1`.
    pub admin_district1: Option<String>,
    /// `adminDistrict2`.
    pub admin_district2: Option<String>,
    /// `postalCode`.
    pub postal_code: Option<String>,
    /// `locality`.
    pub locality: Option<String>,
    /// `isoCountryCode`.
    pub iso_country_code: Option<String>,
}

/// `cx:CT_GeoLocation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocation {
    /// `latitude`.
    pub latitude: Option<Float64>,
    /// `longitude`.
    pub longitude: Option<Float64>,
    /// `entityName`.
    pub entity_name: Option<String>,
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
    /// `address`.
    pub address: Option<Box<Address>>,
}

/// `cx:CT_GeoLocations`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocations {
    /// `geoLocation`.
    pub geo_location: Option<Box<GeoLocation>>,
}

/// `cx:CT_GeoLocationQueryResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQueryResult {
    /// `geoLocationQuery`.
    pub geo_location_query: Option<Box<GeoLocationQuery>>,
    /// `geoLocations`.
    pub geo_locations: Option<Box<GeoLocations>>,
}

/// `cx:CT_GeoLocationQueryResults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoLocationQueryResults {
    /// `geoLocationQueryResult`.
    pub geo_location_query_result: Vec<GeoLocationQueryResult>,
}

/// `cx:CT_GeoPolygon`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoPolygon {
    /// `polygonId`.
    pub polygon_id: Option<String>,
    /// `numPoints`.
    pub num_points: Option<i64>,
    /// `pcaRings`.
    pub pca_rings: Option<String>,
}

/// `cx:CT_GeoPolygons`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoPolygons {
    /// `geoPolygon`.
    pub geo_polygon: Vec<GeoPolygon>,
}

/// `cx:CT_Copyrights`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copyrights {
    /// `copyright`.
    pub copyright: Vec<String>,
}

/// `cx:CT_GeoData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoData {
    /// `entityName`.
    pub entity_name: Option<String>,
    /// `entityId`.
    pub entity_id: Option<String>,
    /// `east`.
    pub east: Option<Float64>,
    /// `west`.
    pub west: Option<Float64>,
    /// `north`.
    pub north: Option<Float64>,
    /// `south`.
    pub south: Option<Float64>,
    /// `geoPolygons`.
    pub geo_polygons: Option<Box<GeoPolygons>>,
    /// `copyrights`.
    pub copyrights: Option<Box<Copyrights>>,
}

/// `cx:CT_GeoDataEntityQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQuery {
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
    /// `entityId`.
    pub entity_id: Option<String>,
}

/// `cx:CT_GeoDataEntityQueryResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQueryResult {
    /// `geoDataEntityQuery`.
    pub geo_data_entity_query: Option<Box<GeoDataEntityQuery>>,
    /// `geoData`.
    pub geo_data: Option<Box<GeoData>>,
}

/// `cx:CT_GeoDataEntityQueryResults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataEntityQueryResults {
    /// `geoDataEntityQueryResult`.
    pub geo_data_entity_query_result: Vec<GeoDataEntityQueryResult>,
}

/// `cx:CT_GeoDataPointQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointQuery {
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
    /// `latitude`.
    pub latitude: Option<Float64>,
    /// `longitude`.
    pub longitude: Option<Float64>,
}

/// `cx:CT_GeoDataPointToEntityQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQuery {
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
    /// `entityId`.
    pub entity_id: Option<String>,
}

/// `cx:CT_GeoDataPointToEntityQueryResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQueryResult {
    /// `geoDataPointQuery`.
    pub geo_data_point_query: Option<Box<GeoDataPointQuery>>,
    /// `geoDataPointToEntityQuery`.
    pub geo_data_point_to_entity_query: Option<Box<GeoDataPointToEntityQuery>>,
}

/// `cx:CT_GeoDataPointToEntityQueryResults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoDataPointToEntityQueryResults {
    /// `geoDataPointToEntityQueryResult`.
    pub geo_data_point_to_entity_query_result: Vec<GeoDataPointToEntityQueryResult>,
}

/// `cx:CT_GeoChildTypes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildTypes {
    /// `entityType`.
    pub entity_type: Vec<EntityTypeValue>,
}

/// `cx:CT_GeoChildEntitiesQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQuery {
    /// `entityId`.
    pub entity_id: Option<String>,
    /// `geoChildTypes`.
    pub geo_child_types: Option<Box<GeoChildTypes>>,
}

/// `cx:CT_GeoHierarchyEntity`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoHierarchyEntity {
    /// `entityName`.
    pub entity_name: Option<String>,
    /// `entityId`.
    pub entity_id: Option<String>,
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
}

/// `cx:CT_GeoChildEntities`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntities {
    /// `geoHierarchyEntity`.
    pub geo_hierarchy_entity: Vec<GeoHierarchyEntity>,
}

/// `cx:CT_GeoChildEntitiesQueryResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQueryResult {
    /// `geoChildEntitiesQuery`.
    pub geo_child_entities_query: Option<Box<GeoChildEntitiesQuery>>,
    /// `geoChildEntities`.
    pub geo_child_entities: Option<Box<GeoChildEntities>>,
}

/// `cx:CT_GeoChildEntitiesQueryResults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoChildEntitiesQueryResults {
    /// `geoChildEntitiesQueryResult`.
    pub geo_child_entities_query_result: Vec<GeoChildEntitiesQueryResult>,
}

/// `cx:CT_GeoParentEntitiesQuery`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQuery {
    /// `entityId`.
    pub entity_id: Option<String>,
}

/// `cx:CT_GeoEntity`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoEntity {
    /// `entityName`.
    pub entity_name: Option<String>,
    /// `entityType`.
    pub entity_type: Option<EntityTypeValue>,
}

/// `cx:CT_GeoParentEntity`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntity {
    /// `entityId`.
    pub entity_id: Option<String>,
}

/// `cx:CT_GeoParentEntitiesQueryResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQueryResult {
    /// `geoParentEntitiesQuery`.
    pub geo_parent_entities_query: Option<Box<GeoParentEntitiesQuery>>,
    /// `geoEntity`.
    pub geo_entity: Option<Box<GeoEntity>>,
    /// `geoParentEntity`.
    pub geo_parent_entity: Option<Box<GeoParentEntity>>,
}

/// `cx:CT_GeoParentEntitiesQueryResults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoParentEntitiesQueryResults {
    /// `geoParentEntitiesQueryResult`.
    pub geo_parent_entities_query_result: Vec<GeoParentEntitiesQueryResult>,
}

/// `cx:CT_Clear`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clear {
    /// `geoLocationQueryResults`.
    pub geo_location_query_results: Option<Box<GeoLocationQueryResults>>,
    /// `geoDataEntityQueryResults`.
    pub geo_data_entity_query_results: Option<Box<GeoDataEntityQueryResults>>,
    /// `geoDataPointToEntityQueryResults`.
    pub geo_data_point_to_entity_query_results: Option<Box<GeoDataPointToEntityQueryResults>>,
    /// `geoChildEntitiesQueryResults`.
    pub geo_child_entities_query_results: Option<Box<GeoChildEntitiesQueryResults>>,
    /// `geoParentEntitiesQueryResults`.
    pub geo_parent_entities_query_results: Option<Box<GeoParentEntitiesQueryResults>>,
}

/// `cx:CT_GeoCache`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeoCacheChoice {
    /// `binary`.
    Binary(String),
    /// `clear`.
    Clear(Box<Clear>),
}

/// `cx:CT_GeoCache`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoCache {
    /// `provider`.
    pub provider: Option<String>,
    /// the repeated choice, in the order the file has it.
    pub choice: Vec<GeoCacheChoice>,
}

/// `cx:CT_Geography`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geography {
    /// `projectionType`.
    pub projection_type: Option<GeoProjectionTypeValue>,
    /// `viewedRegionType`.
    pub viewed_region_type: Option<GeoMappingLevelValue>,
    /// `cultureLanguage`.
    pub culture_language: Option<String>,
    /// `cultureRegion`.
    pub culture_region: Option<String>,
    /// `attribution`.
    pub attribution: Option<String>,
    /// `geoCache`.
    pub geo_cache: Option<Box<GeoCache>>,
}

/// `cx:CT_Statistics`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistics {
    /// `quartileMethod`.
    pub quartile_method: Option<QuartileMethodValue>,
}

/// `cx:CT_SubtotalIndex`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubtotalIndex {
    /// `val`.
    pub val: Option<u32>,
}

/// `cx:CT_Subtotals`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Subtotals {
    /// `idx`.
    pub idx: Vec<SubtotalIndex>,
}

/// `cx:CT_SeriesLayoutProperties`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesLayoutProperties {
    /// `parentLabelLayout`.
    pub parent_label_layout: Option<Box<ParentLabelLayout>>,
    /// `regionLabelLayout`.
    pub region_label_layout: Option<Box<RegionLabelLayout>>,
    /// `visibility`.
    pub visibility: Option<Box<SeriesElementVisibilities>>,
    /// `aggregation`.
    pub aggregation: Option<Box<Aggregation>>,
    /// `binning`.
    pub binning: Option<Box<Binning>>,
    /// `geography`.
    pub geography: Option<Box<Geography>>,
    /// `statistics`.
    pub statistics: Option<Box<Statistics>>,
    /// `subtotals`.
    pub subtotals: Option<Box<Subtotals>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_DataPoint`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataPoint {
    /// `idx`.
    pub idx: Option<u32>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_ExtremeValueColorPosition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtremeValueColorPosition {
}

/// `cx:CT_NumberColorPosition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumberColorPosition {
    /// `val`.
    pub val: Option<Float64>,
}

/// `cx:CT_PercentageColorPosition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PercentageColorPosition {
    /// `val`.
    pub val: Option<Float64>,
}

/// `cx:CT_ValueColorEndPosition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorEndPosition {
    /// `extremeValue`.
    pub extreme_value: Option<Box<ExtremeValueColorPosition>>,
    /// `number`.
    pub number: Option<Box<NumberColorPosition>>,
    /// `percent`.
    pub percent: Option<Box<PercentageColorPosition>>,
}

/// `cx:CT_ValueColorMiddlePosition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorMiddlePosition {
    /// `number`.
    pub number: Option<Box<NumberColorPosition>>,
    /// `percent`.
    pub percent: Option<Box<PercentageColorPosition>>,
}

/// `cx:CT_ValueColorPositions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueColorPositions {
    /// `count`.
    pub count: Option<i32>,
    /// `min`.
    pub min: Option<Box<ValueColorEndPosition>>,
    /// `mid`.
    pub mid: Option<Box<ValueColorMiddlePosition>>,
    /// `max`.
    pub max: Option<Box<ValueColorEndPosition>>,
}

/// `cx:CT_DataLabelVisibilities`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelVisibilities {
    /// `seriesName`.
    pub series_name: Option<bool>,
    /// `categoryName`.
    pub category_name: Option<bool>,
    /// `value`.
    pub value: Option<bool>,
}

/// `cx:CT_DataLabel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabel {
    /// `idx`.
    pub idx: Option<u32>,
    /// `pos`.
    pub pos: Option<DataLabelPosValue>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumberFormat>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `visibility`.
    pub visibility: Option<Box<DataLabelVisibilities>>,
    /// `separator`.
    pub separator: Option<String>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_DataLabelHidden`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelHidden {
    /// `idx`.
    pub idx: Option<u32>,
}

/// `cx:CT_DataLabels`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabels {
    /// `pos`.
    pub pos: Option<DataLabelPosValue>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumberFormat>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `visibility`.
    pub visibility: Option<Box<DataLabelVisibilities>>,
    /// `separator`.
    pub separator: Option<String>,
    /// `dataLabel`.
    pub data_label: Vec<DataLabel>,
    /// `dataLabelHidden`.
    pub data_label_hidden: Vec<DataLabelHidden>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Series`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Series {
    /// `layoutId`.
    pub layout_id: Option<SeriesLayoutValue>,
    /// `hidden`.
    pub hidden: Option<bool>,
    /// `ownerIdx`.
    pub owner_idx: Option<u32>,
    /// `uniqueId`.
    pub unique_id: Option<String>,
    /// `formatIdx`.
    pub format_idx: Option<u32>,
    /// `tx`.
    pub tx: Option<Box<Text>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `valueColors`.
    pub value_colors: Option<Box<ValueColors>>,
    /// `valueColorPositions`.
    pub value_color_positions: Option<Box<ValueColorPositions>>,
    /// `dataPt`.
    pub data_pt: Vec<DataPoint>,
    /// `dataLabels`.
    pub data_labels: Option<Box<DataLabels>>,
    /// `dataId`.
    pub data_id: Option<Box<DataId>>,
    /// `layoutPr`.
    pub layout_pr: Option<Box<SeriesLayoutProperties>>,
    /// `axisId`.
    pub axis_id: Vec<u32>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Legend`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Legend {
    /// `pos`.
    pub pos: Option<SidePosValue>,
    /// `align`.
    pub align: Option<PosAlignValue>,
    /// `overlay`.
    pub overlay: Option<bool>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `offset`.
    pub offset: Option<Box<Offset>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_PlotSurface`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotSurface {
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_PlotAreaRegion`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotAreaRegion {
    /// `plotSurface`.
    pub plot_surface: Option<Box<PlotSurface>>,
    /// `series`.
    pub series: Vec<Series>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_PlotArea`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotArea {
    /// `plotAreaRegion`.
    pub plot_area_region: Option<Box<PlotAreaRegion>>,
    /// `axis`.
    pub axis: Vec<Axis>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Chart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chart {
    /// `title`.
    pub title: Option<Box<ChartTitle>>,
    /// `plotArea`.
    pub plot_area: Option<Box<PlotArea>>,
    /// `legend`.
    pub legend: Option<Box<Legend>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Binding`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binding {
    /// `name`.
    pub name: Option<String>,
    /// `id`.
    pub id: Option<u32>,
    /// `type`.
    pub type_: Option<String>,
}

/// `cx:CT_Bindings`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    /// `binding`.
    pub binding: Vec<Binding>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Artifact`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Artifact {
    /// `source`.
    pub source: Option<String>,
    /// `name`.
    pub name: Option<String>,
    /// `type`.
    pub type_: Option<ArtifactTypeValue>,
    /// the element's text.
    pub value: Option<String>,
}

/// `cx:CT_Artifacts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Artifacts {
    /// `artifact`.
    pub artifact: Vec<Artifact>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_Dashboard`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dashboard {
    /// `entrypoint`.
    pub entrypoint: Option<String>,
    /// `bindings`.
    pub bindings: Option<Box<Bindings>>,
    /// `artifacts`.
    pub artifacts: Option<Box<Artifacts>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_FormatOverride`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatOverride {
    /// `idx`.
    pub idx: Option<u32>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `cx:CT_FormatOverrides`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatOverrides {
    /// `fmtOvr`.
    pub fmt_ovr: Vec<FormatOverride>,
}

/// `cx:CT_HeaderFooter`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    /// `alignWithMargins`.
    pub align_with_margins: Option<bool>,
    /// `differentOddEven`.
    pub different_odd_even: Option<bool>,
    /// `differentFirst`.
    pub different_first: Option<bool>,
    /// `oddHeader`.
    pub odd_header: Option<String>,
    /// `oddFooter`.
    pub odd_footer: Option<String>,
    /// `evenHeader`.
    pub even_header: Option<String>,
    /// `evenFooter`.
    pub even_footer: Option<String>,
    /// `firstHeader`.
    pub first_header: Option<String>,
    /// `firstFooter`.
    pub first_footer: Option<String>,
}

/// `cx:CT_PageMargins`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMargins {
    /// `l`.
    pub l: Option<Float64>,
    /// `r`.
    pub r: Option<Float64>,
    /// `t`.
    pub t: Option<Float64>,
    /// `b`.
    pub b: Option<Float64>,
    /// `header`.
    pub header: Option<Float64>,
    /// `footer`.
    pub footer: Option<Float64>,
}

/// `cx:CT_PageSetup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSetup {
    /// `paperSize`.
    pub paper_size: Option<u32>,
    /// `firstPageNumber`.
    pub first_page_number: Option<u32>,
    /// `orientation`.
    pub orientation: Option<PageOrientationValue>,
    /// `blackAndWhite`.
    pub black_and_white: Option<bool>,
    /// `draft`.
    pub draft: Option<bool>,
    /// `useFirstPageNumber`.
    pub use_first_page_number: Option<bool>,
    /// `horizontalDpi`.
    pub horizontal_dpi: Option<i32>,
    /// `verticalDpi`.
    pub vertical_dpi: Option<i32>,
    /// `copies`.
    pub copies: Option<u32>,
}

/// `cx:CT_PrintSettings`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintSettings {
    /// `headerFooter`.
    pub header_footer: Option<Box<HeaderFooter>>,
    /// `pageMargins`.
    pub page_margins: Option<Box<PageMargins>>,
    /// `pageSetup`.
    pub page_setup: Option<Box<PageSetup>>,
}

/// `cx:CT_ChartSpace`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartSpace {
    /// `version`.
    pub version: Option<String>,
    /// `featureList`.
    pub feature_list: Option<String>,
    /// `fallbackImg`.
    pub fallback_img: Option<String>,
    /// `chartData`.
    pub chart_data: Option<Box<ChartData>>,
    /// `chart`.
    pub chart: Option<Box<Chart>>,
    /// `dashboard`.
    pub dashboard: Option<Box<Dashboard>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `clrMapOvr`.
    pub clr_map_ovr: Option<Retained>,
    /// `fmtOvrs`.
    pub fmt_ovrs: Option<Box<FormatOverrides>>,
    /// `printSettings`.
    pub print_settings: Option<Box<PrintSettings>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}
